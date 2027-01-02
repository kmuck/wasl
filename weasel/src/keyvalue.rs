//! `wasi:keyvalue/store`, the proposal of wit/keyvalue (specification § 14.2), in the
//! memory of `weasel` or on Redis (`--kv redis://…`).
//!
//! - A bucket is a namespace of keys: on Redis, the key `k` of the bucket `sessions` is
//!   `sessions:k`. Any identifier opens a bucket.
//! - The store is shared by every instance, as a database would be: the memory store
//!   lives as long as `weasel`, and is empty when it starts.
//! - `atomics` and `batch` are not provided yet.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use redis::AsyncCommands;
use redis::aio::ConnectionManager;
use wasmtime::component::{HasData, Linker, Resource, ResourceTable};

use crate::error::{Error, Result};

mod bindings {
    wasmtime::component::bindgen!({
        path: "wit/keyvalue",
        world: "wasi:keyvalue/imports",
        imports: { default: async | trappable },
        with: {
            "wasi:keyvalue/store.bucket": super::Bucket,
        },
    });
}

use bindings::wasi::keyvalue::store::{self, Error as KvError, KeyResponse};

/// Where the buckets are kept.
#[derive(Clone)]
pub enum Store {
    /// In the memory of `weasel`: bucket, then key.
    Memory(Arc<Mutex<HashMap<String, BTreeMap<String, Vec<u8>>>>>),
    /// On a Redis server, through one multiplexed connection that reconnects.
    Redis(ConnectionManager),
}

impl Default for Store {
    fn default() -> Store {
        Store::Memory(Arc::default())
    }
}

impl Store {
    /// The store of `--kv`: `memory`, or the URL of a Redis server. Redis is connected
    /// at once, so that a wrong URL shows when `weasel` starts.
    pub async fn new(spec: Option<&str>) -> Result<Store> {
        match spec {
            None | Some("memory") => Ok(Store::default()),
            Some(url) if url.starts_with("redis://") || url.starts_with("rediss://") => {
                let failed =
                    |e: redis::RedisError| Error::new(format!("cannot connect to `{url}`: {e}"));
                let client = redis::Client::open(url).map_err(failed)?;
                let manager = ConnectionManager::new(client).await.map_err(failed)?;
                Ok(Store::Redis(manager))
            }
            Some(other) => Err(Error::new(format!(
                "invalid `--kv {other}`: expected `memory` or `redis://…`"
            ))),
        }
    }
}

/// A `bucket`: its identifier.
pub struct Bucket {
    name: String,
}

/// What the functions of `wasi:keyvalue` reach in the store of an instance.
pub struct KvView<'a> {
    pub store: &'a Store,
    pub table: &'a mut ResourceTable,
}

struct HasKv;

impl HasData for HasKv {
    type Data<'a> = KvView<'a>;
}

/// Adds `wasi:keyvalue/store` to `linker`.
pub fn add_to_linker<T: Send + 'static>(
    linker: &mut Linker<T>,
    view: fn(&mut T) -> KvView<'_>,
) -> wasmtime::Result<()> {
    store::add_to_linker::<T, HasKv>(linker, view)
}

type Answer<T> = wasmtime::Result<std::result::Result<T, KvError>>;

fn redis_error(e: redis::RedisError) -> KvError {
    KvError::Other(e.to_string())
}

impl KvView<'_> {
    fn bucket(&self, bucket: &Resource<Bucket>) -> wasmtime::Result<String> {
        Ok(self.table.get(bucket)?.name.clone())
    }
}

impl store::Host for KvView<'_> {
    async fn open(&mut self, identifier: String) -> Answer<Resource<Bucket>> {
        Ok(Ok(self.table.push(Bucket { name: identifier })?))
    }
}

impl store::HostBucket for KvView<'_> {
    async fn get(&mut self, bucket: Resource<Bucket>, key: String) -> Answer<Option<Vec<u8>>> {
        let name = self.bucket(&bucket)?;
        Ok(match self.store {
            Store::Memory(m) => Ok(m
                .lock()
                .unwrap()
                .get(&name)
                .and_then(|b| b.get(&key))
                .cloned()),
            Store::Redis(r) => r
                .clone()
                .get::<_, Option<Vec<u8>>>(format!("{name}:{key}"))
                .await
                .map_err(redis_error),
        })
    }

    async fn set(&mut self, bucket: Resource<Bucket>, key: String, value: Vec<u8>) -> Answer<()> {
        let name = self.bucket(&bucket)?;
        Ok(match self.store {
            Store::Memory(m) => {
                m.lock()
                    .unwrap()
                    .entry(name)
                    .or_default()
                    .insert(key, value);
                Ok(())
            }
            Store::Redis(r) => r
                .clone()
                .set::<_, _, ()>(format!("{name}:{key}"), value)
                .await
                .map_err(redis_error),
        })
    }

    async fn delete(&mut self, bucket: Resource<Bucket>, key: String) -> Answer<()> {
        let name = self.bucket(&bucket)?;
        Ok(match self.store {
            Store::Memory(m) => {
                if let Some(b) = m.lock().unwrap().get_mut(&name) {
                    b.remove(&key);
                }
                Ok(())
            }
            Store::Redis(r) => r
                .clone()
                .del::<_, ()>(format!("{name}:{key}"))
                .await
                .map_err(redis_error),
        })
    }

    async fn exists(&mut self, bucket: Resource<Bucket>, key: String) -> Answer<bool> {
        let name = self.bucket(&bucket)?;
        Ok(match self.store {
            Store::Memory(m) => Ok(m
                .lock()
                .unwrap()
                .get(&name)
                .is_some_and(|b| b.contains_key(&key))),
            Store::Redis(r) => r
                .clone()
                .exists::<_, bool>(format!("{name}:{key}"))
                .await
                .map_err(redis_error),
        })
    }

    async fn list_keys(
        &mut self,
        bucket: Resource<Bucket>,
        cursor: Option<String>,
    ) -> Answer<KeyResponse> {
        let name = self.bucket(&bucket)?;
        Ok(match self.store {
            // Every key at once, in order.
            Store::Memory(m) => Ok(KeyResponse {
                keys: m
                    .lock()
                    .unwrap()
                    .get(&name)
                    .map(|b| b.keys().cloned().collect())
                    .unwrap_or_default(),
                cursor: None,
            }),
            // One `SCAN` per call; its cursor is the cursor of `list-keys`.
            Store::Redis(r) => {
                let start: u64 = match cursor.as_deref().map(str::parse) {
                    None => 0,
                    Some(Ok(n)) => n,
                    Some(Err(_)) => return Ok(Err(KvError::Other("invalid cursor".into()))),
                };
                let prefix = format!("{name}:");
                let scanned: redis::RedisResult<(u64, Vec<String>)> = redis::cmd("SCAN")
                    .arg(start)
                    .arg("MATCH")
                    .arg(format!("{}*", glob_escape(&prefix)))
                    .arg("COUNT")
                    .arg(100)
                    .query_async(&mut r.clone())
                    .await;
                scanned
                    .map_err(redis_error)
                    .map(|(next, keys)| KeyResponse {
                        keys: keys
                            .into_iter()
                            .filter_map(|k| k.strip_prefix(&prefix).map(str::to_string))
                            .collect(),
                        cursor: (next != 0).then(|| next.to_string()),
                    })
            }
        })
    }

    async fn drop(&mut self, rep: Resource<Bucket>) -> wasmtime::Result<()> {
        self.table.delete(rep)?;
        Ok(())
    }
}

/// `s` with the special characters of a Redis `MATCH` pattern escaped.
fn glob_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '*' | '?' | '[' | ']' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

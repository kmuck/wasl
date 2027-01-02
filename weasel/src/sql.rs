//! `wasi:sql`, the proposal of wit/sql, on Postgres (specification § 14.2). A database
//! is named by the component (`connection.open("users")`) and given to `weasel` with
//! `--sql users=postgres://…`: the component never sees the URL or its password.
//!
//! - Each database has one pool of connections, shared by every instance: an instance
//!   per request does not open a connection per request.
//! - A `connection` holds a connection of the pool until it is released.
//! - `statement.prepare` takes its parameters as strings. They are sent to Postgres as
//!   text, which reads each one as the type that the query gives it, as `psql` does.
//!   Placeholders are written `?`, as in the WIT, or `$1`.
//! - `query` returns the cells of every row one after the other, each with the name of
//!   its column: the draft has no type for a row of several columns.

use std::collections::HashMap;
use std::sync::Arc;

use deadpool_postgres::{Manager, ManagerConfig, Object, Pool, RecyclingMethod};
use tokio_postgres::types::{Format, IsNull, ToSql, Type, to_sql_checked};
use wasmtime::component::{HasData, Linker, Resource, ResourceTable};

use crate::error::{Error, Result};

mod bindings {
    wasmtime::component::bindgen!({
        path: "wit/sql",
        world: "wasi:sql/imports",
        imports: { default: async | trappable },
        with: {
            "wasi:sql/types.connection": super::Connection,
            "wasi:sql/types.statement": super::Statement,
            "wasi:sql/types.error": super::SqlError,
        },
    });
}

use bindings::wasi::sql::{readwrite, types};

/// The databases given with `--sql`, by name.
#[derive(Clone, Default)]
pub struct Databases {
    pools: Arc<HashMap<String, Pool>>,
}

impl Databases {
    /// The databases of `--sql <name>=<url>`. Nothing connects yet.
    pub fn new(specs: &[String]) -> Result<Databases> {
        let mut pools = HashMap::new();
        for spec in specs {
            let Some((name, url)) = spec.split_once('=') else {
                return Err(Error::new(format!(
                    "invalid `--sql {spec}`: expected `<name>=postgres://…`"
                )));
            };
            let config: tokio_postgres::Config = url
                .parse()
                .map_err(|e| Error::new(format!("invalid URL for database `{name}`: {e}")))?;
            let manager = Manager::from_config(
                config,
                tokio_postgres::NoTls,
                ManagerConfig {
                    recycling_method: RecyclingMethod::Fast,
                },
            );
            let pool = Pool::builder(manager)
                .max_size(POOL_SIZE)
                .build()
                .map_err(|e| Error::new(format!("cannot create the pool of `{name}`: {e}")))?;
            if pools.insert(name.to_string(), pool).is_some() {
                return Err(Error::new(format!("database `{name}` is given twice")));
            }
        }
        Ok(Databases {
            pools: Arc::new(pools),
        })
    }

    /// Connects once to every database, so that a wrong URL or password shows when
    /// `weasel` starts rather than at the first request.
    pub async fn check(&self) -> Result<()> {
        for (name, pool) in self.pools.iter() {
            let _connection = pool.get().await.map_err(|e| {
                Error::new(format!(
                    "cannot connect to database `{name}`: {}",
                    chain(&e)
                ))
            })?;
        }
        Ok(())
    }
}

/// The connections of one database that its pool keeps, for all the instances.
const POOL_SIZE: usize = 16;

/// A `connection`: a connection taken from the pool, given back when it is released.
pub struct Connection {
    client: Object,
}

/// A `statement`: the query, with `$n` placeholders, and its parameters.
pub struct Statement {
    query: String,
    params: Vec<String>,
}

/// An `error`: its message.
pub struct SqlError {
    message: String,
}

/// What the functions of `wasi:sql` reach in the store of an instance.
pub struct SqlView<'a> {
    pub databases: &'a Databases,
    pub table: &'a mut ResourceTable,
}

struct HasSql;

impl HasData for HasSql {
    type Data<'a> = SqlView<'a>;
}

/// Adds `wasi:sql/types` and `wasi:sql/readwrite` to `linker`.
pub fn add_to_linker<T: Send + 'static>(
    linker: &mut Linker<T>,
    view: fn(&mut T) -> SqlView<'_>,
) -> wasmtime::Result<()> {
    types::add_to_linker::<T, HasSql>(linker, view)?;
    readwrite::add_to_linker::<T, HasSql>(linker, view)?;
    Ok(())
}

impl SqlView<'_> {
    fn error(&mut self, message: String) -> wasmtime::Result<Resource<SqlError>> {
        Ok(self.table.push(SqlError { message })?)
    }
}

impl types::Host for SqlView<'_> {}

impl types::HostConnection for SqlView<'_> {
    async fn open(
        &mut self,
        name: String,
    ) -> wasmtime::Result<std::result::Result<Resource<Connection>, Resource<SqlError>>> {
        let Some(pool) = self.databases.pools.get(&name) else {
            return Ok(Err(self.error(format!(
                "no database `{name}`: give it to weasel with `--sql {name}=postgres://…`"
            ))?));
        };
        match pool.get().await {
            Ok(client) => Ok(Ok(self.table.push(Connection { client })?)),
            Err(e) => Ok(Err(self.error(format!(
                "cannot connect to database `{name}`: {}",
                chain(&e)
            ))?)),
        }
    }

    async fn drop(&mut self, rep: Resource<Connection>) -> wasmtime::Result<()> {
        self.table.delete(rep)?;
        Ok(())
    }
}

impl types::HostStatement for SqlView<'_> {
    async fn prepare(
        &mut self,
        query: String,
        params: Vec<String>,
    ) -> wasmtime::Result<std::result::Result<Resource<Statement>, Resource<SqlError>>> {
        let query = numbered(&query);
        Ok(Ok(self.table.push(Statement { query, params })?))
    }

    async fn drop(&mut self, rep: Resource<Statement>) -> wasmtime::Result<()> {
        self.table.delete(rep)?;
        Ok(())
    }
}

impl types::HostError for SqlView<'_> {
    async fn trace(&mut self, error: Resource<SqlError>) -> wasmtime::Result<String> {
        Ok(self.table.get(&error)?.message.clone())
    }

    async fn drop(&mut self, rep: Resource<SqlError>) -> wasmtime::Result<()> {
        self.table.delete(rep)?;
        Ok(())
    }
}

impl readwrite::Host for SqlView<'_> {
    async fn query(
        &mut self,
        c: Resource<Connection>,
        q: Resource<Statement>,
    ) -> wasmtime::Result<std::result::Result<Vec<types::Row>, Resource<SqlError>>> {
        let rows = {
            let statement = self.table.get(&q)?;
            let params = text_params(&statement.params);
            let client = &self.table.get(&c)?.client;
            client.query(&statement.query, &refs(&params)).await
        };
        let rows = match rows {
            Ok(rows) => rows,
            Err(e) => return Ok(Err(self.error(chain(&e))?)),
        };
        let mut cells = Vec::new();
        for row in &rows {
            for (i, column) in row.columns().iter().enumerate() {
                match cell(row, i) {
                    Ok(value) => cells.push(types::Row {
                        field_name: column.name().to_string(),
                        value,
                    }),
                    Err(message) => {
                        return Ok(Err(
                            self.error(format!("column `{}`: {message}", column.name()))?
                        ));
                    }
                }
            }
        }
        Ok(Ok(cells))
    }

    async fn exec(
        &mut self,
        c: Resource<Connection>,
        q: Resource<Statement>,
    ) -> wasmtime::Result<std::result::Result<u32, Resource<SqlError>>> {
        let done = {
            let statement = self.table.get(&q)?;
            let params = text_params(&statement.params);
            let client = &self.table.get(&c)?.client;
            client.execute(&statement.query, &refs(&params)).await
        };
        match done {
            Ok(n) => Ok(Ok(u32::try_from(n).unwrap_or(u32::MAX))),
            Err(e) => Ok(Err(self.error(chain(&e))?)),
        }
    }
}

/// The value of column `i` of `row`, for the types that `data-type` has. Another type
/// is cast in the query: `created_at::text`.
fn cell(row: &tokio_postgres::Row, i: usize) -> std::result::Result<types::DataType, String> {
    use types::DataType as D;
    let ty = row.columns()[i].type_();
    let get = |e: tokio_postgres::Error| chain(&e);
    let value = match *ty {
        Type::BOOL => row
            .try_get::<_, Option<bool>>(i)
            .map_err(get)?
            .map(D::Boolean),
        Type::INT2 => row
            .try_get::<_, Option<i16>>(i)
            .map_err(get)?
            .map(|n| D::Int32(n.into())),
        Type::INT4 => row.try_get::<_, Option<i32>>(i).map_err(get)?.map(D::Int32),
        Type::INT8 => row.try_get::<_, Option<i64>>(i).map_err(get)?.map(D::Int64),
        Type::OID => row
            .try_get::<_, Option<u32>>(i)
            .map_err(get)?
            .map(D::Uint32),
        Type::FLOAT4 => row
            .try_get::<_, Option<f32>>(i)
            .map_err(get)?
            .map(|x| D::Float(x.into())),
        Type::FLOAT8 => row
            .try_get::<_, Option<f64>>(i)
            .map_err(get)?
            .map(D::Double),
        Type::TEXT | Type::VARCHAR | Type::BPCHAR | Type::NAME | Type::UNKNOWN => row
            .try_get::<_, Option<String>>(i)
            .map_err(get)?
            .map(D::Str),
        Type::BYTEA => row
            .try_get::<_, Option<Vec<u8>>>(i)
            .map_err(get)?
            .map(D::Binary),
        _ => {
            return Err(format!(
                "type `{ty}` has no value in wasi:sql: cast it in the query, as `{}::text`",
                row.columns()[i].name()
            ));
        }
    };
    Ok(value.unwrap_or(D::Null))
}

/// `query` with its `?` placeholders numbered as Postgres writes them, `$1`, `$2`…,
/// except inside quotes. A query without `?` is unchanged.
fn numbered(query: &str) -> String {
    let mut out = String::with_capacity(query.len());
    let mut quote = None;
    let mut n = 0;
    for c in query.chars() {
        match (quote, c) {
            (None, '\'' | '"') => quote = Some(c),
            (Some(q), _) if q == c => quote = None,
            (None, '?') => {
                n += 1;
                out.push_str(&format!("${n}"));
                continue;
            }
            _ => {}
        }
        out.push(c);
    }
    out
}

/// A parameter sent as text: Postgres reads it as the type the query gives it.
#[derive(Debug)]
struct Text<'a>(&'a str);

impl ToSql for Text<'_> {
    fn to_sql(
        &self,
        _ty: &Type,
        out: &mut bytes::BytesMut,
    ) -> std::result::Result<IsNull, Box<dyn std::error::Error + Sync + Send>> {
        out.extend_from_slice(self.0.as_bytes());
        Ok(IsNull::No)
    }

    fn accepts(_ty: &Type) -> bool {
        true
    }

    fn encode_format(&self, _ty: &Type) -> Format {
        Format::Text
    }

    to_sql_checked!();
}

fn text_params(params: &[String]) -> Vec<Text<'_>> {
    params.iter().map(|p| Text(p)).collect()
}

fn refs<'a>(params: &'a [Text<'a>]) -> Vec<&'a (dyn ToSql + Sync)> {
    params.iter().map(|p| p as &(dyn ToSql + Sync)).collect()
}

/// An error with its causes: `db error: ERROR: relation "users" does not exist`.
fn chain(error: &dyn std::error::Error) -> String {
    let mut message = error.to_string();
    let mut source = error.source();
    while let Some(e) = source {
        let text = e.to_string();
        if !message.contains(&text) {
            message.push_str(": ");
            message.push_str(&text);
        }
        source = e.source();
    }
    message
}

#[cfg(test)]
mod tests {
    use super::numbered;

    #[test]
    fn numbers_placeholders_outside_quotes() {
        assert_eq!(
            numbered("SELECT '?' FROM t WHERE a = ? AND \"b?\" = ?"),
            "SELECT '?' FROM t WHERE a = $1 AND \"b?\" = $2"
        );
        assert_eq!(numbered("SELECT $1"), "SELECT $1");
    }
}

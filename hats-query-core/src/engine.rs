//! The query engine over the mounted HATS catalogs.

use crate::adql::{AdqlContext as _, register_adql};
use crate::configuration::{MountConfig, TapTableConfig};
use crate::hats::{HatsError, HatsTableProvider};
use crate::store::{Location, Storage};
use crate::tables::{TableSet, TableSource};
use crate::tap::{KnownTables, TapSchema, tap_schema_tables};
use crate::{CoreErrorKind, CoreResult};
use bytes::Bytes;
use datafusion::catalog::{MemorySchemaProvider, TableProvider};
use datafusion::common::{DataFusionError, TableReference};
use datafusion::datasource::MemTable;
use datafusion::execution::SendableRecordBatchStream;
use datafusion::object_store::path::Path;
use datafusion::prelude::SessionContext;
use snafu::{OptionExt as _, ResultExt as _, Snafu};
use std::sync::Arc;
use tokio::sync::OnceCell;

/// A query engine reading from the virtual file system.
pub struct Engine {
    /// The storage system: the mount tree and external locations.
    storage: Storage,
    tables: KnownTables,
    /// DataFusion session with ADQL functions and TAP tables, lazily initialized.
    ctx: OnceCell<SessionContext>,
}

impl Engine {
    /// Builds an engine serving the `tables` stored in the `mounts`.
    pub fn new(mounts: Vec<MountConfig>, tables: Vec<TapTableConfig>) -> CoreResult<Self> {
        let storage = Storage::from_mount_configs(mounts)?;
        let tables = KnownTables::from_tap_table_configs(&storage, tables)?;
        Ok(Self {
            storage,
            tables,
            ctx: OnceCell::new(),
        })
    }

    /// Queryable tables: the known tables and the TAP_SCHEMA tables, grouped by schema.
    pub async fn table_set(&self) -> CoreResult<TableSet> {
        let known = self.tables.named_tables().await?;
        Ok(TableSet::new(known.into_iter().chain(tap_schema_tables()))?)
    }

    async fn ctx(&self) -> CoreResult<&SessionContext> {
        self.ctx
            .get_or_try_init(async || {
                let ctx = SessionContext::new();
                register_adql(&ctx);
                self.storage.register_object_stores(&ctx);
                register_tables(&ctx, &self.table_set().await?).await?;
                Ok(ctx)
            })
            .await
    }

    /// Plans an ADQL query, returns the stream of its results.
    pub async fn query(&self, adql: &str) -> CoreResult<SendableRecordBatchStream> {
        Ok(self.ctx().await?.adql(adql).await?.execute_stream().await?)
    }

    /// Reads the whole object at `path`, a server path inside the mounts.
    pub async fn read_bytes(&self, path: &Path) -> CoreResult<Bytes> {
        Ok(self
            .storage
            .resolve(&Location::Mounted(path.clone()))?
            .read_bytes()
            .await?)
    }
}

/// Registers the `tables` in the session's default catalog, creating their DataFusion schemas if
/// needed.
async fn register_tables(ctx: &SessionContext, tables: &TableSet) -> CoreResult<()> {
    let tap_schema = TapSchema::new(tables)?;
    for table in tables.tables() {
        let name = table.name();
        let provider: Arc<dyn TableProvider> = match table.source() {
            TableSource::Hats(hats) => Arc::new(
                HatsTableProvider::new(hats.clone())
                    .await
                    .context(LoadTableSnafu { name })?,
            ),
            TableSource::TapSchema => {
                let batch = tap_schema.batch(name)?;
                Arc::new(
                    MemTable::try_new(batch.schema(), vec![vec![batch.clone()]])
                        .context(RegisterTableSnafu { name })?,
                )
            }
        };
        let table_ref = TableReference::from(name);
        if let Some(df_schema_name) = table_ref.schema() {
            register_df_schema_if_missing(ctx, df_schema_name, name)?;
        }
        ctx.register_table(table_ref, provider)
            .context(RegisterTableSnafu { name })?;
    }
    Ok(())
}

/// Registers an empty DataFusion schema (a namespace of tables, not an Arrow schema) in the
/// session's default catalog, if it has none with this name, for the table `table_name`.
fn register_df_schema_if_missing(
    ctx: &SessionContext,
    df_schema_name: &str,
    table_name: &str,
) -> Result<(), EngineError> {
    let catalog_name = ctx.state().config_options().catalog.default_catalog.clone();
    let catalog = ctx
        .catalog(&catalog_name)
        .context(MissingDefaultCatalogSnafu {
            name: &catalog_name,
        })?;
    if catalog.schema(df_schema_name).is_none() {
        catalog
            .register_schema(df_schema_name, Arc::new(MemorySchemaProvider::new()))
            .context(RegisterTableSnafu { name: table_name })?;
    }
    Ok(())
}

/// Failure of the engine to set up its session.
#[derive(Debug, Snafu)]
#[snafu(visibility(pub(crate)))]
#[non_exhaustive]
pub enum EngineError {
    /// Failure to load a served table.
    #[snafu(display("Cannot load table '{name}'"))]
    LoadTable {
        name: String,
        #[snafu(source(from(HatsError, Box::new)))]
        source: Box<HatsError>,
        #[snafu(implicit)]
        location: snafu::Location,
    },
    /// Failure to register a table in the session.
    #[snafu(display("Cannot register table '{name}'"))]
    RegisterTable {
        name: String,
        #[snafu(source(from(DataFusionError, Box::new)))]
        source: Box<DataFusionError>,
        #[snafu(implicit)]
        location: snafu::Location,
    },
    /// Session without its default catalog.
    #[snafu(display("Default catalog '{name}' is not found"))]
    MissingDefaultCatalog {
        name: String,
        #[snafu(implicit)]
        location: snafu::Location,
    },
}

impl EngineError {
    /// Category of the error.
    pub fn kind(&self) -> CoreErrorKind {
        match self {
            Self::LoadTable { source, .. } => source.kind(),
            Self::RegisterTable { .. } | Self::MissingDefaultCatalog { .. } => {
                CoreErrorKind::Internal
            }
        }
    }
}

impl From<EngineError> for DataFusionError {
    fn from(error: EngineError) -> Self {
        crate::CoreError::from(error).into()
    }
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;

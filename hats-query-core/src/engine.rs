//! The query engine over the mounted HATS catalogs.

use crate::adql::{
    AdqlContext as _, AdqlLimits, AdqlOptions, AdqlVersion, IMPLEMENTED_FEATURES, register_adql,
};
use crate::configuration::{MountConfig, TapTableConfig};
use crate::hats::HatsTableProvider;
use crate::store::{Location, Storage};
use crate::tables::{TableSet, TableSource};
use crate::tap::{KnownTables, TapSchema, tap_schema_tables};
use bytes::Bytes;
use datafusion::catalog::{MemorySchemaProvider, TableProvider};
use datafusion::common::{DataFusionError, Result as DFResult, TableReference};
use datafusion::datasource::MemTable;
use datafusion::execution::SendableRecordBatchStream;
use datafusion::object_store::path::Path;
use datafusion::prelude::SessionContext;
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
    /// What ADQL queries of the service may have.
    ///
    /// There are no user defined functions yet. The limits keep the parser and the planner within
    /// the 2 MiB stack of a Tokio worker, unit tests of ADQL check them.
    pub const ADQL_OPTIONS: AdqlOptions = AdqlOptions {
        version: AdqlVersion::V2_1,
        features: IMPLEMENTED_FEATURES,
        function_prefixes: &[],
        limits: AdqlLimits {
            max_length: 64 * 1024,
            max_nesting: 51,
            max_operations: 100,
        },
    };

    /// Builds an engine serving the `tables` stored in the `mounts`.
    pub fn new(mounts: Vec<MountConfig>, tables: Vec<TapTableConfig>) -> DFResult<Self> {
        let storage = Storage::from_mount_configs(mounts)?;
        let tables = KnownTables::from_tap_table_configs(&storage, tables)?;
        Ok(Self {
            storage,
            tables,
            ctx: OnceCell::new(),
        })
    }

    /// Queryable tables: the known tables and the TAP_SCHEMA tables, grouped by schema.
    pub async fn table_set(&self) -> DFResult<TableSet> {
        let known = self.tables.named_tables().await?;
        TableSet::new(known.into_iter().chain(tap_schema_tables()))
    }

    async fn ctx(&self) -> DFResult<&SessionContext> {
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
    pub async fn query(&self, adql: &str) -> DFResult<SendableRecordBatchStream> {
        self.ctx()
            .await?
            .adql(adql, Self::ADQL_OPTIONS)
            .await?
            .execute_stream()
            .await
    }

    /// Reads the whole object at `path`, a server path inside the mounts.
    pub async fn read_bytes(&self, path: &Path) -> DFResult<Bytes> {
        self.storage
            .resolve(&Location::Mounted(path.clone()))?
            .read_bytes()
            .await
    }
}

/// Registers the `tables` in the session's default catalog, creating their DataFusion schemas if
/// needed.
async fn register_tables(ctx: &SessionContext, tables: &TableSet) -> DFResult<()> {
    let tap_schema = TapSchema::new(tables)?;
    for table in tables.tables() {
        let provider: Arc<dyn TableProvider> = match table.source() {
            TableSource::Hats(hats) => Arc::new(
                HatsTableProvider::new(hats.clone())
                    .await
                    .map_err(|e| e.context(format!("Cannot load table '{}'", table.name())))?,
            ),
            TableSource::TapSchema => {
                let batch = tap_schema.batch(table.name())?;
                Arc::new(MemTable::try_new(
                    batch.schema(),
                    vec![vec![batch.clone()]],
                )?)
            }
        };
        let table_ref = TableReference::from(table.name());
        if let Some(df_schema_name) = table_ref.schema() {
            register_df_schema_if_missing(ctx, df_schema_name)?;
        }
        ctx.register_table(table_ref, provider)?;
    }
    Ok(())
}

/// Registers an empty DataFusion schema (a namespace of tables, not an Arrow schema) in the
/// session's default catalog, if it has none with this name.
fn register_df_schema_if_missing(ctx: &SessionContext, df_schema_name: &str) -> DFResult<()> {
    let catalog_name = ctx.state().config_options().catalog.default_catalog.clone();
    let catalog = ctx.catalog(&catalog_name).ok_or_else(|| {
        DataFusionError::Internal(format!("Default catalog '{catalog_name}' is not found"))
    })?;
    if catalog.schema(df_schema_name).is_none() {
        catalog.register_schema(df_schema_name, Arc::new(MemorySchemaProvider::new()))?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;

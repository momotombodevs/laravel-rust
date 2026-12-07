use laravel::storage::{self, Disk, NotFound};
use laravel::stream::TryStreamExt;
use laravel::time::Timestamp;
use serde_json::Value;

use crate::error::ClockworkError;
use crate::id::RequestId;
use crate::metadata::RequestMetadata;

const DISK: &str = "local";
const DIRECTORY: &str = "clockwork";
const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;

pub(crate) struct RequestStore {
    disk: Disk,
}

impl RequestStore {
    pub(crate) fn open() -> laravel::Result<Self> {
        Ok(Self {
            disk: storage::disk(DISK)?,
        })
    }

    pub(crate) async fn save(
        &self,
        request: &RequestMetadata,
        max_requests: usize,
    ) -> laravel::Result<()> {
        let contents = serde_json::to_vec(request).map_err(ClockworkError::from)?;
        self.disk.put(&path(&request.id), contents).await?;

        let ids = self.ids().await?;
        let excess = ids.len().saturating_sub(max_requests);
        for id in ids.iter().take(excess) {
            self.disk.delete(&path(id)).await?;
        }
        Ok(())
    }

    pub(crate) async fn find(&self, id: &RequestId) -> laravel::Result<Option<Value>> {
        match self.disk.get_with_limit(&path(id), MAX_FILE_BYTES).await {
            Ok(contents) => Ok(Some(
                serde_json::from_slice(&contents).map_err(ClockworkError::from)?,
            )),
            Err(error) if error.is::<NotFound>() => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub(crate) async fn find_all(&self, ids: &[RequestId]) -> laravel::Result<Vec<Value>> {
        let mut requests = Vec::with_capacity(ids.len());
        for id in ids {
            requests.extend(self.find(id).await?);
        }
        Ok(requests)
    }

    pub(crate) async fn ids(&self) -> laravel::Result<Vec<RequestId>> {
        let files: Vec<String> = self.disk.files(DIRECTORY).try_collect().await?;
        let mut ids: Vec<RequestId> = files
            .iter()
            .filter_map(|file| {
                file.strip_prefix(DIRECTORY)?
                    .strip_prefix('/')?
                    .strip_suffix(".json")?
                    .parse()
                    .ok()
            })
            .collect();
        ids.sort();
        Ok(ids)
    }

    pub(crate) async fn delete_older_than(&self, cutoff: Timestamp) -> laravel::Result<usize> {
        let mut deleted = 0;
        for id in self.ids().await? {
            if id.started().is_none_or(|started| started < cutoff) {
                self.disk.delete(&path(&id)).await?;
                deleted += 1;
            }
        }
        Ok(deleted)
    }
}

fn path(id: &RequestId) -> String {
    format!("{DIRECTORY}/{id}.json")
}

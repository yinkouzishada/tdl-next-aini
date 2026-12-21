//! On-demand thumbnail fetching over the shared media lane pool.

use tdl_protocol::FileLocation;

use crate::{CancelToken, EngineError, EngineHandle};

/// Safe `upload.getFile` limit for thumbnails (multiple of 4096 and divides 1 MiB).
const THUMB_CHUNK_LIMIT: i32 = 256 * 1024;
/// Hard ceiling for a single thumbnail; real Telegram thumbnails are tens of KiB.
const MAX_THUMB_BYTES: usize = 2 * 1024 * 1024;

/// Downloads one small thumbnail rendition (photo size `m`/`x`/`s` or document thumb)
/// through the shared media lane pool without touching task state, bitmaps, or history.
///
/// The returned bytes are raw thumbnail payload; callers validate the image signature.
pub async fn fetch_thumbnail_bytes(
    engine: &EngineHandle,
    location: &FileLocation,
    cancel: &CancelToken,
) -> Result<Vec<u8>, EngineError> {
    if cancel.is_cancelled() {
        return Err(EngineError::Canceled);
    }
    let pool = engine.pool();
    let dc_id = location.dc_id();
    let lane = match pool.acquire_media_lane_proto(dc_id, None, cancel).await? {
        Ok(lane) => lane,
        Err(err) => return Err(err.into()),
    };
    let mut out: Vec<u8> = Vec::new();
    let mut offset: u64 = 0;
    loop {
        if cancel.is_cancelled() {
            return Err(EngineError::Canceled);
        }
        let chunk = pool
            .media_pool()
            .get_file_chunk(
                &lane,
                location,
                offset,
                THUMB_CHUNK_LIMIT,
                false,
                false,
                None,
            )
            .await?;
        if chunk.bytes.is_empty() {
            break;
        }
        if out.len().saturating_add(chunk.bytes.len()) > MAX_THUMB_BYTES {
            return Err(EngineError::Protocol(
                "thumbnail exceeds the 2 MiB size limit".to_string(),
            ));
        }
        out.extend_from_slice(&chunk.bytes);
        if chunk.bytes.len() < usize::try_from(THUMB_CHUNK_LIMIT).unwrap_or(usize::MAX) {
            break;
        }
        offset = offset.saturating_add(chunk.bytes.len() as u64);
    }
    if out.is_empty() {
        return Err(EngineError::Protocol(
            "empty thumbnail response".to_string(),
        ));
    }
    Ok(out)
}

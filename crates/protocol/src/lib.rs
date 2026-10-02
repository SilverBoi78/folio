pub mod api;
mod frame;

pub use frame::{
    DENIED_BAD_DOC, DENIED_NOT_A_MEMBER, DENIED_READ_ONLY, DocKey, Frame, FrameError,
    MAX_DOC_NAME_LEN, MSG_SAVED, MSG_UNSUBSCRIBE, awareness_removal,
};
pub use yrs::sync::{AwarenessUpdate, Message, SyncMessage};

pub const PROTOCOL_VERSION: u32 = 1;

pub const API_PREFIX: &str = "/api/v1";

pub const SYNC_PATH: &str = "/api/v1/sync";

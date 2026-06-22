use crate::cli::ServerRegion;

pub const IV: &[u8; 16] = b"PatcherSDK000000";

#[derive(Debug, Clone)]
pub struct RegionConstants {
    pub key: &'static [u8; 16],
    pub base_urls: &'static [&'static str],
}

pub const GLOBAL_CONSTANTS: RegionConstants = RegionConstants {
    key: b"3000001@Patcher0",
    base_urls: &[
        "https://ntecdn1.perfectworld.com/clientRes/publish_PC",
        "https://ntecdn2.perfectworld.com/clientRes/publish_PC",
    ],
};

pub const CN_CONSTANTS: RegionConstants = RegionConstants {
    key: b"1289@Patcher0000",
    base_urls: &[
        "https://yhcdn1.wmupd.com/clientRes/publish_PC",
        "https://yhcdn2.wmupd.com/clientRes/publish_PC",
    ],
};

impl ServerRegion {
    /// `"global"` or `"cn"`.
    pub fn dir_name(&self) -> &str {
        match self {
            ServerRegion::Global => "global",
            ServerRegion::CN => "cn",
            ServerRegion::Both => {
                unreachable!("dir_name() called on Both — split with to_vec() first")
            }
        }
    }

    pub fn constants(&self) -> &'static RegionConstants {
        match self {
            ServerRegion::Global => &GLOBAL_CONSTANTS,
            ServerRegion::CN => &CN_CONSTANTS,
            ServerRegion::Both => {
                unreachable!("constants() called on Both — split with to_vec() first")
            }
        }
    }

    /// Expands `Both` → `[Global, CN]`, otherwise a single-element vec.
    pub fn to_vec(&self) -> Vec<ServerRegion> {
        match self {
            ServerRegion::Both => vec![ServerRegion::Global, ServerRegion::CN],
            other => vec![other.clone()],
        }
    }
}

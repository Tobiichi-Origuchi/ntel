pub const IV: &[u8; 16] = b"PatcherSDK000000";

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

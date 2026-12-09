pub(crate) const MPV_EVENT_SHUTDOWN: u32 = 1;
pub(crate) const MPV_EVENT_END_FILE: u32 = 7;
pub(crate) const MPV_EVENT_FILE_LOADED: u32 = 8;
pub(crate) const MPV_EVENT_PLAYBACK_RESTART: u32 = 21;

pub(crate) trait VideoRuntime: Send + Sync {
    fn command(&self, command: &str) -> Result<(), String>;
    #[cfg(feature = "production")]
    fn open(&self, path: &str) -> Result<(), String>;
    fn property_string(&self, name: &str) -> Option<String>;
    fn property_f64(&self, name: &str) -> Option<f64> {
        self.property_string(name)?.parse().ok()
    }
    fn property_bool(&self, name: &str) -> bool {
        self.property_string(name).as_deref() == Some("yes")
    }
    fn wait_event(&self, timeout: f64) -> Option<MpvEventView>;
}

pub(crate) struct MpvEventView {
    pub event_id: u32,
    pub error: i32,
}

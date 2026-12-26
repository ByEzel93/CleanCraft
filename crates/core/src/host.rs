//! The system whose rules count. All rules live here side by side, so that each can be tried on any computer.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Host {
    #[default]
    Mac,
    Windows,
    Linux,
}

impl Host {
    /// The one this was built for.
    pub const HERE: Self = if cfg!(target_os = "macos") {
        Self::Mac
    } else if cfg!(windows) {
        Self::Windows
    } else {
        Self::Linux
    };
}

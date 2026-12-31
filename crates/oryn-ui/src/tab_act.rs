#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TabAct {
    Pin,
    Unpin,
    GoHome,
    CloseOthers,
    CloseRight,
}

impl TabAct {
    pub const ALL: [TabAct; 5] = [
        TabAct::Pin,
        TabAct::Unpin,
        TabAct::GoHome,
        TabAct::CloseOthers,
        TabAct::CloseRight,
    ];
}

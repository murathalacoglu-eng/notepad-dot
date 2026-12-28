//! egui stores the actual layout after every frame, including transient clamps.
//! Keep the user's split unless they are dragging this panel's separator.
use egui::{Context, Id, containers::panel::PanelState};

#[must_use]
pub(crate) struct Split {
    pub id: Id,
    ctx: Context,
    prior: Option<PanelState>,
}

pub(crate) fn remember(ctx: &Context, id: impl Into<Id>) -> Split {
    let id = id.into();
    Split {
        id,
        ctx: ctx.clone(),
        prior: PanelState::load(ctx, id),
    }
}

impl Drop for Split {
    fn drop(&mut self) {
        // Both kinds of egui 0.33 panel use this child ID for the drag grip.
        if let Some(state) = self.prior.take()
            && !self.ctx.is_being_dragged(self.id.with("__resize"))
        {
            self.ctx
                .data_mut(|data| data.insert_persisted(self.id, state));
        }
    }
}

#[cfg(windows)]
pub(crate) fn hidden(ctx: &Context) -> bool {
    ctx.input(|i| i.viewport().minimized == Some(true))
        || ctx.available_rect().height() < 100.
        || ctx.available_rect().width() < 100.
}

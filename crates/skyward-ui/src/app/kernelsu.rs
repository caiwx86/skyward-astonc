//! The KernelSU page's own state: what the runtime read of each slot's
//! `init_boot`, so the page can say what is installed and what a patch
//! would write there.

use super::*;

impl App {
    /// What the runtime last read of the two slots' KernelSU versions. The
    /// page is refreshed only when something changed, so a periodic read
    /// does not redraw it for nothing.
    pub fn set_kernelsu_slots(&mut self, slots: [KernelSuSlot; 2]) {
        if self.state.kernelsu_slots == slots {
            return;
        }
        self.state.kernelsu_slots = slots;
        self.refresh();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_rows_follow_what_the_runtime_read() {
        let mut app = App::new(Screen::KernelSu, 1264, 2780, 560.0);
        let mut slots = [KernelSuSlot::waiting(Slot::A), KernelSuSlot::waiting(Slot::B)];
        slots[0].installed = Some("v4.1.0-07ca95c7@BakaSU".into());
        slots[0].installed_kmi = Some("android13-5.15".into());
        slots[0].pending = Some("v4.2.0-rc3-07ca95c7@BakaSU".into());
        slots[0].pending_kmi = Some("android13-5.15".into());
        slots[0].status = KernelSuStatus::Update;
        app.set_kernelsu_slots(slots.clone());
        assert_eq!(app.state.kernelsu_slots, slots);
    }
}

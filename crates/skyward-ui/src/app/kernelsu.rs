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

    /// A patch just wrote `slot`: what is now installed is the module the
    /// page listed as pending. Show that at once; the inspection that
    /// follows reads both slots anew and is the final word.
    pub fn kernelsu_patched(&mut self, slot: Slot) {
        let mut slots = self.state.kernelsu_slots.clone();
        if let Some(row) = slots.iter_mut().find(|row| row.slot == slot) {
            row.installed = row.pending.clone();
            row.installed_kmi = row.pending_kmi.clone();
            row.status = KernelSuStatus::UpToDate;
        }
        self.set_kernelsu_slots(slots);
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

    #[test]
    fn a_patch_result_shows_in_the_installed_row_at_once() {
        let mut app = App::new(Screen::KernelSu, 1264, 2780, 560.0);
        let mut slots = [KernelSuSlot::waiting(Slot::A), KernelSuSlot::waiting(Slot::B)];
        slots[0].installed = Some("v4.1.0@BakaSU".into());
        slots[0].pending = Some("v4.2.0@BakaSU".into());
        slots[0].pending_kmi = Some("android13-5.15".into());
        slots[0].status = KernelSuStatus::Update;
        slots[1].pending = Some("v4.2.0@BakaSU".into());
        slots[1].pending_kmi = Some("android13-5.15".into());
        slots[1].status = KernelSuStatus::NotPatched;
        app.set_kernelsu_slots(slots);
        app.kernelsu_patched(Slot::B);
        assert_eq!(app.state.kernelsu_slots[0].installed.as_deref(), Some("v4.1.0@BakaSU"), "the other slot is left alone");
        assert_eq!(app.state.kernelsu_slots[1].installed.as_deref(), Some("v4.2.0@BakaSU"));
        assert_eq!(app.state.kernelsu_slots[1].installed_kmi.as_deref(), Some("android13-5.15"));
        assert_eq!(app.state.kernelsu_slots[1].status, KernelSuStatus::UpToDate);
    }
}

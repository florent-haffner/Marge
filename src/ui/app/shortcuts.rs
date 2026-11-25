//! Keyboard shortcuts.

use egui::{Key, KeyboardShortcut, Modifiers};

use super::{Phase, StrataApp, View};

impl StrataApp {
    // -- keyboard ------------------------------------------------------------

    pub(super) fn shortcuts(&mut self, ctx: &egui::Context) {
        let cmd = |k| KeyboardShortcut::new(Modifiers::COMMAND, k);
        let keys = [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
        ];
        for (i, key) in keys.into_iter().enumerate() {
            if ctx.input_mut(|inp| inp.consume_shortcut(&cmd(key))) {
                self.set_view(View::ALL[i]);
            }
        }
        if ctx.input_mut(|i| i.consume_shortcut(&cmd(Key::O))) {
            self.pick_folder();
        }
        if ctx.input_mut(|i| i.consume_shortcut(&cmd(Key::R)))
            && let Some(t) = &self.tree
        {
            let root = t.root_path.clone();
            self.start_scan(root);
        }
        if ctx.input_mut(|i| i.consume_shortcut(&cmd(Key::B))) {
            self.sidebar_collapsed = !self.sidebar_collapsed;
        }
        if ctx.input_mut(|i| i.consume_shortcut(&cmd(Key::F))) && self.tree.is_some() {
            self.set_view(View::Files);
            self.focus_filter = true;
        }
        // Navigation inside the tree, unless a text field has the keyboard.
        let typing = ctx.memory(|m| m.focused().is_some());
        if !typing && matches!(self.phase, Phase::Ready) {
            let up = ctx.input_mut(|i| {
                i.consume_key(Modifiers::NONE, Key::Backspace)
                    || i.consume_shortcut(&cmd(Key::ArrowUp))
            });
            if up && let Some(parent) = self.tree.as_ref().and_then(|t| t.node(self.focus).parent) {
                self.set_focus(parent);
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                self.selected = None;
            }
        }
    }
}

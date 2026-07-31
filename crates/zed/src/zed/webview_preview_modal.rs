use editor::Editor;
use gpui::{
    App, AppContext as _, Context, DismissEvent, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, Render, SharedString, Styled, WeakEntity, Window, actions,
    div,
};
use ui::{
    ActiveTheme, Color, FluentBuilder, Label, LabelCommon, LabelSize, ParentElement, StyledExt,
    h_flex, v_flex,
};
use workspace::{ModalView, Workspace};

use super::webview_preview::{WebViewItem, parse_preview_url};

actions!(webview, [Open]);

pub fn register(workspace: &mut Workspace) {
    workspace.register_action(|workspace, _: &Open, window, cx| {
        let workspace_handle = cx.weak_entity();
        workspace.toggle_modal(window, cx, move |window, cx| {
            OpenWebViewModal::new(workspace_handle, window, cx)
        });
    });
}

struct OpenWebViewModal {
    editor: Entity<Editor>,
    workspace: WeakEntity<Workspace>,
    last_error: Option<SharedString>,
}

impl OpenWebViewModal {
    fn new(workspace: WeakEntity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let editor = cx.new(|cx| {
            let mut editor = Editor::single_line(window, cx);
            editor.set_placeholder_text("http://127.0.0.1:4178/", window, cx);
            editor
        });
        Self {
            editor,
            workspace,
            last_error: None,
        }
    }

    fn cancel(&mut self, _: &menu::Cancel, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(DismissEvent);
    }

    fn confirm(&mut self, _: &menu::Confirm, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.editor.read(cx).text(cx).trim().to_owned();
        if input.is_empty() {
            cx.emit(DismissEvent);
            return;
        }

        let url = match parse_preview_url(&input) {
            Ok(url) => url,
            Err(error) => {
                self.last_error = Some(error.to_string().into());
                cx.notify();
                return;
            }
        };

        let item = cx.new(|cx| WebViewItem::new(url, window, cx));
        match self.workspace.update(cx, |workspace, cx| {
            workspace.add_item_to_active_pane(Box::new(item), None, true, window, cx);
        }) {
            Ok(()) => cx.emit(DismissEvent),
            Err(error) => {
                self.last_error = Some(format!("Unable to open WebView: {error}").into());
                cx.notify();
            }
        }
    }
}

impl EventEmitter<DismissEvent> for OpenWebViewModal {}
impl ModalView for OpenWebViewModal {}

impl Focusable for OpenWebViewModal {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.editor.focus_handle(cx)
    }
}

impl Render for OpenWebViewModal {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .key_context("OpenWebViewModal")
            .on_action(cx.listener(Self::cancel))
            .on_action(cx.listener(Self::confirm))
            .elevation_3(cx)
            .w_96()
            .overflow_hidden()
            .child(div().p_2().border_b_1().child(self.editor.clone()))
            .child(
                h_flex()
                    .bg(cx.theme().colors().editor_background)
                    .rounded_b_sm()
                    .w_full()
                    .p_2()
                    .when_some(self.last_error.clone(), |this, error| {
                        this.child(Label::new(error).size(LabelSize::Small).color(Color::Error))
                    })
                    .when(self.last_error.is_none(), |this| {
                        this.child(
                            Label::new("Enter an HTTP, HTTPS, or file URL.")
                                .size(LabelSize::Small)
                                .color(Color::Muted),
                        )
                    }),
            )
    }
}

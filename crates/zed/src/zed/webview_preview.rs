use std::{cell::Cell, rc::Rc};

use anyhow::{Result, anyhow, bail};
use gpui::{
    App, Bounds, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement,
    Pixels, Render, SharedString, Styled, Subscription, Window, canvas, div,
};
use ui::{ActiveTheme, Color, Icon, IconName, Label, LabelCommon, ParentElement, h_flex};
use workspace::Item;
use wry::{
    Rect, WebView, WebViewBuilder,
    dpi::{LogicalPosition, LogicalSize},
};

pub(super) fn parse_preview_url(input: &str) -> Result<url::Url> {
    let url =
        url::Url::parse(input.trim()).map_err(|error| anyhow!("invalid webview URL: {error}"))?;
    match url.scheme() {
        "file" | "http" | "https" => Ok(url),
        scheme => bail!("unsupported webview URL scheme: {scheme}"),
    }
}

enum WebViewState {
    Ready {
        webview: Rc<WebView>,
        bounds: Rc<Cell<Option<Rect>>>,
        visible: Rc<Cell<bool>>,
    },
    Error(SharedString),
}

pub(super) struct WebViewItem {
    url: url::Url,
    focus_handle: FocusHandle,
    state: WebViewState,
    _subscriptions: Vec<Subscription>,
}

impl WebViewItem {
    pub(super) fn new(url: url::Url, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        let state = match WebViewBuilder::new()
            .with_url(url.as_str())
            .with_visible(false)
            .with_bounds(Rect {
                position: LogicalPosition::new(0.0, 0.0).into(),
                size: LogicalSize::new(1.0, 1.0).into(),
            })
            .with_navigation_handler(|candidate| parse_preview_url(&candidate).is_ok())
            .build_as_child(window)
        {
            Ok(webview) => WebViewState::Ready {
                webview: Rc::new(webview),
                bounds: Rc::new(Cell::new(None)),
                visible: Rc::new(Cell::new(false)),
            },
            Err(error) => WebViewState::Error(format!("Unable to create WebView: {error}").into()),
        };
        let subscriptions = vec![
            cx.on_focus_in(&focus_handle, window, |this, window, _| {
                this.set_visible(window.is_window_active());
            }),
            cx.on_focus_out(&focus_handle, window, |this, _, _, _| {
                this.set_visible(false);
            }),
            cx.observe_window_activation(window, |this, window, cx| {
                let visible =
                    window.is_window_active() && this.focus_handle.contains_focused(window, cx);
                this.set_visible(visible);
            }),
        ];
        Self {
            url,
            focus_handle,
            state,
            _subscriptions: subscriptions,
        }
    }

    fn set_visible(&self, visible: bool) {
        if let WebViewState::Ready {
            webview,
            visible: state,
            ..
        } = &self.state
        {
            set_webview_visibility(webview, state, visible);
        }
    }
}

fn set_webview_visibility(webview: &WebView, state: &Cell<bool>, visible: bool) {
    if state.get() == visible {
        return;
    }
    match webview.set_visible(visible) {
        Ok(()) => state.set(visible),
        Err(error) => log::error!("failed to update WebView visibility: {error}"),
    }
}

impl EventEmitter<()> for WebViewItem {}

impl Focusable for WebViewItem {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Item for WebViewItem {
    type Event = ();

    fn tab_content_text(&self, _: usize, _: &App) -> SharedString {
        self.url.host_str().unwrap_or("WebView").to_owned().into()
    }

    fn tab_icon(&self, _: &Window, _: &App) -> Option<Icon> {
        Some(Icon::new(IconName::ToolWeb))
    }

    fn deactivated(&mut self, _: &mut Window, _: &mut Context<Self>) {
        self.set_visible(false);
    }

    fn workspace_deactivated(&mut self, _: &mut Window, _: &mut Context<Self>) {
        self.set_visible(false);
    }
}

impl Render for WebViewItem {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match &self.state {
            WebViewState::Error(error) => h_flex()
                .size_full()
                .justify_center()
                .items_center()
                .child(Label::new(error.clone()).color(Color::Error))
                .into_any_element(),
            WebViewState::Ready {
                webview,
                bounds,
                visible,
            } => {
                let webview = webview.clone();
                let current_bounds = bounds.clone();
                let visible = visible.clone();
                let focus_handle = self.focus_handle.clone();
                canvas(
                    |_, _, _| {},
                    move |bounds: Bounds<Pixels>, _, window, cx| {
                        let bounds = Rect {
                            position: LogicalPosition::new(
                                f64::from(bounds.origin.x.as_f32()),
                                f64::from(bounds.origin.y.as_f32()),
                            )
                            .into(),
                            size: LogicalSize::new(
                                f64::from(bounds.size.width.as_f32()),
                                f64::from(bounds.size.height.as_f32()),
                            )
                            .into(),
                        };
                        if current_bounds.get() != Some(bounds) {
                            match webview.set_bounds(bounds) {
                                Ok(()) => current_bounds.set(Some(bounds)),
                                Err(error) => {
                                    log::error!("failed to update WebView bounds: {error}")
                                }
                            }
                        }
                        set_webview_visibility(
                            &webview,
                            &visible,
                            window.is_window_active() && focus_handle.contains_focused(window, cx),
                        );
                    },
                )
                .size_full()
                .into_any_element()
            }
        };

        div()
            .track_focus(&self.focus_handle)
            .size_full()
            .bg(cx.theme().colors().editor_background)
            .child(content)
    }
}

#[cfg(test)]
mod tests {
    use super::parse_preview_url;

    #[test]
    fn accepts_local_http_url() {
        let url = parse_preview_url("http://127.0.0.1:4178/dashboard.html")
            .expect("local HTTP URLs should be supported");

        assert_eq!(url.scheme(), "http");
        assert_eq!(url.port(), Some(4178));
    }

    #[test]
    fn rejects_javascript_url() {
        let error = parse_preview_url("javascript:alert('xss')")
            .expect_err("script URLs must not be supported");

        assert_eq!(
            error.to_string(),
            "unsupported webview URL scheme: javascript"
        );
    }
}

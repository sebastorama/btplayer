use std::{
    path::PathBuf,
    sync::mpsc::{self, Sender},
    time::Duration,
};

use anyhow::Context as _;
use btplayer::{
    player::Player,
    ui::PlayerView,
    view::{Action, State},
};
use gpui::{App, AppContext, Bounds, PathPromptOptions, WindowBounds, WindowOptions, px, size};

fn choose_media(cx: &App, actions: Sender<Action>, folder: bool) {
    let choice = cx.prompt_for_paths(PathPromptOptions {
        directories: folder,
        files: !folder,
        multiple: !folder,
        prompt: Some("Add to playlist".into()),
    });
    cx.spawn(async move |_| match choice.await {
        Ok(Ok(Some(paths))) => {
            let _ = actions.send(Action::Import(paths));
        }
        Ok(Ok(None)) => {}
        Ok(Err(error)) => eprintln!("Could not open the file picker: {error}"),
        Err(error) => eprintln!("File picker unavailable: {error}"),
    })
    .detach();
}

fn main() -> anyhow::Result<()> {
    let config = dirs::config_dir().context("Cannot find a configuration directory")?;
    let mut state = State::default();
    let mut player = Player::open(config.join("btplayer/playlist.json"), &mut state)?;
    let paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    if !paths.is_empty() {
        player.dispatch(Action::Import(paths), &mut state);
    }
    gpui_platform::application().run(move |cx| {
        let (actions, queue) = mpsc::channel();
        let bounds = Bounds::centered(None, size(px(1200.), px(720.)), cx);
        let view_actions = actions.clone();
        let pending_window = cx.open_window(
            WindowOptions {
                app_id: Some("btplayer".into()),
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(900.), px(545.))),
                ..Default::default()
            },
            move |window, cx| {
                window.set_window_title("BTPlayer");
                cx.new(|cx| {
                    let mut view = PlayerView::new(view_actions, cx);
                    view.state = state;
                    view
                })
            },
        );
        cx.activate(true);
        cx.spawn(async move |cx| {
            let window = pending_window
                .await
                .expect("Could not open the BTPlayer window");
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(20))
                    .await;
                let update = window.update(cx, |view, _, cx| {
                    let mut changed = player.tick(&mut view.state);
                    for action in queue.try_iter() {
                        match action {
                            Action::AddFolder => choose_media(cx, actions.clone(), true),
                            Action::AddFiles => choose_media(cx, actions.clone(), false),
                            _ => player.dispatch(action, &mut view.state),
                        }
                        changed = true;
                    }
                    if changed {
                        cx.notify();
                    }
                });
                if update.is_err() {
                    drop(player);
                    cx.update(|cx| cx.quit());
                    break;
                }
            }
        })
        .detach();
    });
    Ok(())
}

use bevy::prelude::*;
use boltrunner_client::{ControlLobby, Session, SessionPhase};
use boltrunner_shared::{
    level,
    match_state::{LobbyPlayer, MatchMode, MatchState},
    protocol::LobbyAction,
};

pub(crate) struct LobbyPlugin;
impl Plugin for LobbyPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup).add_systems(
            Update,
            (interact, present)
                .chain()
                .after(boltrunner_client::update_session),
        );
    }
}

#[derive(Component)]
struct Screen;
#[derive(Component)]
struct Roster;
#[derive(Component)]
enum Label {
    Summary,
    MapName,
    Mode,
    Ready,
}
#[derive(Component, Clone, Copy)]
enum ButtonAction {
    Mode(MatchMode),
    Ready,
    Start,
    Leave,
}

const BUTTON_COLOR: Color = Color::srgb(0.09, 0.16, 0.21);
const PRIMARY_COLOR: Color = Color::srgb(0.12, 0.4, 0.46);

fn setup(mut commands: Commands) {
    commands
        .spawn((
            Screen,
            GlobalZIndex(910),
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                padding: UiRect::all(px(20)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(Color::srgb(0.028, 0.04, 0.066)),
        ))
        .with_children(|root| {
            root.spawn(Node {
                width: px(560),
                max_width: percent(100),
                flex_direction: FlexDirection::Column,
                row_gap: px(8),
                ..default()
            })
            .with_children(|panel| {
                panel.spawn((
                    Text::new("Match lobby"),
                    TextFont::from_font_size(FontSize::Px(30.0)),
                ));
                panel
                    .spawn(Node {
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::SpaceBetween,
                        column_gap: px(8),
                        ..default()
                    })
                    .with_children(|row| {
                        row.spawn((
                            Text::new(""),
                            Label::MapName,
                            TextColor(Color::srgb(0.58, 0.75, 0.79)),
                        ));
                        row.spawn(crate::title::menu_button_with_label(
                            crate::map_menu::OpenMapMenu,
                            BUTTON_COLOR,
                            Text::new("Change map"),
                        ))
                        .insert(Node {
                            display: Display::None,
                            min_height: px(32),
                            padding: UiRect::horizontal(px(10)),
                            align_items: AlignItems::Center,
                            ..default()
                        });
                    });
                panel.spawn((Text::new(""), Label::Mode));
                panel
                    .spawn(Node {
                        column_gap: px(8),
                        ..default()
                    })
                    .with_children(|choices| {
                        for mode in [MatchMode::Deathmatch, MatchMode::Instagib] {
                            choices.spawn(button(ButtonAction::Mode(mode), Text::new(mode.name())));
                        }
                    });
                panel.spawn((
                    Roster,
                    Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: px(2),
                        ..default()
                    },
                ));
                panel.spawn((Text::new(""), Label::Summary));
                panel.spawn(button(
                    ButtonAction::Ready,
                    (Text::new("Ready"), Label::Ready),
                ));
                panel.spawn(button(ButtonAction::Start, Text::new("Start match")));
                panel.spawn(button(ButtonAction::Leave, Text::new("Leave lobby")));
            });
        });
}

fn button(action: ButtonAction, label: impl Bundle) -> impl Bundle {
    let mode_choice = matches!(action, ButtonAction::Mode(_));
    (
        Button,
        action,
        Node {
            min_height: px(38),
            padding: UiRect::horizontal(px(14)),
            align_items: AlignItems::Center,
            flex_grow: if mode_choice { 1.0 } else { 0.0 },
            flex_basis: if mode_choice { px(0) } else { Val::Auto },
            ..default()
        },
        BackgroundColor(BUTTON_COLOR),
        children![(label, TextFont::from_font_size(FontSize::Px(17.0)))],
    )
}

fn interact(
    session: Res<Session>,
    rounds: Query<&MatchState>,
    map_menu: Res<crate::map_menu::MapMenu>,
    buttons: Query<(&Interaction, &ButtonAction), Changed<Interaction>>,
    mut commands: Commands,
) {
    let (Some(id), Ok(round)) = (session.lobby_member, rounds.single()) else {
        return;
    };
    if session.phase != SessionPhase::Lobby || !session.map_ready || map_menu.open {
        return;
    }
    let player = round.lobby.iter().find(|player| player.id == id);
    for (_, action) in buttons
        .iter()
        .filter(|(interaction, _)| **interaction == Interaction::Pressed)
    {
        let action = match action {
            ButtonAction::Mode(mode)
                if round.waiting
                    && round.is_host(id)
                    && *mode != round.mode
                    && mode.available_on(&round.map) =>
            {
                Some(LobbyAction::SetMode(*mode))
            }
            ButtonAction::Ready if round.waiting => {
                player.map(|player| LobbyAction::Ready(!player.ready))
            }
            ButtonAction::Start if round.can_start(id) => Some(LobbyAction::Start),
            ButtonAction::Leave => Some(LobbyAction::Leave),
            _ => None,
        };
        if let Some(action) = action {
            commands.trigger(ControlLobby(action));
        }
    }
}

fn present(
    mut commands: Commands,
    session: Res<Session>,
    rounds: Query<&MatchState>,
    roster: Single<Entity, With<Roster>>,
    mut screen: Single<&mut Node, With<Screen>>,
    mut map_button: Single<
        &mut Node,
        (
            With<crate::map_menu::OpenMapMenu>,
            Without<Screen>,
            Without<ButtonAction>,
        ),
    >,
    mut buttons: Query<
        (&ButtonAction, &Interaction, &mut Node, &mut BackgroundColor),
        Without<Screen>,
    >,
    mut labels: Query<(&mut Text, &Label)>,
    mut previous: Local<(Option<u64>, Vec<LobbyPlayer>)>,
) {
    if session.phase != SessionPhase::Lobby {
        screen.display = Display::None;
        return;
    }
    screen.display = Display::Flex;
    let (Some(id), Ok(round)) = (session.lobby_member, rounds.single()) else {
        return;
    };
    let host = round.is_host(id);
    let map_display = if host && round.waiting && session.map_ready {
        Display::Flex
    } else {
        Display::None
    };
    if map_button.display != map_display {
        map_button.display = map_display;
    }
    let player = round.lobby.iter().find(|player| player.id == id);
    let can_start = round.can_start(id);
    if previous.0 != Some(id) || previous.1 != round.lobby {
        previous.0 = Some(id);
        previous.1.clone_from(&round.lobby);
        commands
            .entity(*roster)
            .despawn_children()
            .with_children(|list| {
                for (index, member) in round.lobby.iter().enumerate() {
                    let [r, g, b] = member.color.rgb();
                    let nickname = if member.id == id {
                        format!("{} (you)", member.nickname)
                    } else {
                        member.nickname.clone()
                    };
                    let status = match (index == 0, member.ready) {
                        (true, true) => "Host · ready",
                        (true, false) => "Host · not ready",
                        (false, true) => "Ready",
                        (false, false) => "Not ready",
                    };
                    list.spawn((
                        Node {
                            min_height: px(27),
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::SpaceBetween,
                            column_gap: px(10),
                            padding: UiRect::horizontal(px(10)),
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.055, 0.082, 0.12)),
                        children![
                            (Text::new(nickname), TextColor(Color::srgb(r, g, b))),
                            (Text::new(status), TextColor(Color::srgb(0.71, 0.81, 0.84))),
                        ],
                    ));
                }
            });
    }
    for (action, interaction, mut node, mut color) in &mut buttons {
        let (visible, enabled, base) = match action {
            ButtonAction::Mode(mode) => (
                round.waiting && host && MatchMode::Instagib.available_on(&round.map),
                true,
                if *mode == round.mode {
                    PRIMARY_COLOR
                } else {
                    BUTTON_COLOR
                },
            ),
            ButtonAction::Ready => (round.waiting, player.is_some(), PRIMARY_COLOR),
            ButtonAction::Start => (round.waiting && host, can_start, PRIMARY_COLOR),
            ButtonAction::Leave => (true, true, BUTTON_COLOR),
        };
        let display = if visible {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        let background = if !enabled {
            Color::srgb(0.075, 0.11, 0.14)
        } else if *interaction != Interaction::None {
            base.mix(&Color::WHITE, 0.15)
        } else {
            base
        };
        if color.0 != background {
            color.0 = background;
        }
    }
    for (mut text, kind) in &mut labels {
        let label = match kind {
            Label::MapName => level::data().name.as_str(),
            Label::Mode => {
                let mode = format!("{} · {}", round.mode.name(), round.mode.description());
                if text.0 != mode {
                    text.0 = mode;
                }
                continue;
            }
            Label::Ready if player.is_some_and(|member| member.ready) => "Cancel ready",
            Label::Ready => "Ready",
            Label::Summary if !round.waiting => "Match in progress. Waiting for the next round.",
            Label::Summary if can_start => "Everyone is ready.",
            Label::Summary if host => "You can start once everyone is ready.",
            Label::Summary => "The host starts once everyone is ready.",
        };
        if text.0 != label {
            text.0 = label.into();
        }
    }
}

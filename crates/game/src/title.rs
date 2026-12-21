//! The title screen and nickname editor are shared by browser and native clients.
use bevy::{
    input::keyboard::{Key, KeyboardInput},
    prelude::*,
};
use boltrunner_client::{JoinGame, Session, SessionPhase};
use boltrunner_shared::{
    PlayerId,
    nickname::{self, MAX_NICKNAME_CHARS},
    player_color::{PALETTE, PlayerColor},
};

pub struct TitlePlugin;
impl Plugin for TitlePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<NicknameDraft>()
            .insert_resource(crate::player_settings::PlayerSettings::load())
            .add_systems(Startup, setup)
            .add_systems(
                Update,
                (
                    edit,
                    navigate,
                    crate::player_settings::edit,
                    present,
                    highlight_menu_buttons,
                )
                    .chain()
                    .after(boltrunner_client::update_session),
            );
    }
}

#[derive(Resource, Default)]
pub(crate) struct NicknameDraft {
    value: String,
    color: u8,
    error: Option<String>,
    selected: bool,
    composing: bool,
    pub(crate) page: TitlePage,
}
#[derive(Component)]
struct TitleScreen;
#[derive(Component, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum TitlePage {
    #[default]
    Main,
    Setup,
    Settings,
}

#[derive(Component)]
pub(crate) struct NavigateTo(pub TitlePage);
#[derive(Component)]
struct MenuButtonColor(Color);
#[derive(Component)]
struct NicknameText;
#[derive(Component)]
struct StatusText;
#[derive(Component)]
struct PlayButton;
#[derive(Component)]
struct PlayLabel;
#[derive(Component)]
struct ColorChoice(u8);
#[derive(Component)]
struct OccupiedMark(u8);

fn setup(mut commands: Commands) {
    commands
        .spawn((
            TitleScreen,
            GlobalZIndex(900),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                padding: UiRect::all(px(24)),
                ..default()
            },
            BackgroundColor(Color::srgb(0.028, 0.04, 0.066)),
        ))
        .with_children(|root| {
            root.spawn((
                TitlePage::Main,
                Node {
                    width: px(420),
                    max_width: percent(100),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::FlexStart,
                    row_gap: px(16),
                    padding: UiRect::axes(px(24), px(32)),
                    border: UiRect::left(px(4)),
                    ..default()
                },
                BorderColor::all(Color::srgb(0.34, 0.92, 0.86)),
                BackgroundColor(Color::srgb(0.055, 0.082, 0.12)),
            ))
            .with_children(|menu| {
                menu.spawn((
                    Text::new("BOLTRUNNER"),
                    TextFont {
                        font_size: FontSize::Px(32.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.91, 0.98, 1.0)),
                ));
                menu.spawn(menu_button(
                    "Play",
                    NavigateTo(TitlePage::Setup),
                    Color::srgb(0.12, 0.4, 0.46),
                ));
                menu.spawn(menu_button(
                    "Settings",
                    NavigateTo(TitlePage::Settings),
                    Color::srgb(0.09, 0.16, 0.21),
                ));
                menu.spawn(menu_button(
                    "Characters",
                    crate::character_menu::OpenCharacters,
                    Color::srgb(0.09, 0.16, 0.21),
                ));
            });
            root.spawn((
                TitlePage::Setup,
                Node {
                    display: Display::None,
                    width: px(420),
                    max_width: percent(100),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(14),
                    ..default()
                },
            ))
            .with_children(|panel| {
                panel.spawn((
                    Text::new("Player setup"),
                    TextFont {
                        font_size: FontSize::Px(30.0),
                        ..default()
                    },
                ));
                panel
                    .spawn((
                        Node {
                            min_height: px(58),
                            padding: UiRect::all(px(16)),
                            border: UiRect::all(px(2)),
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.09, 0.12, 0.16)),
                        BorderColor::all(Color::srgb(0.3, 0.75, 0.8)),
                    ))
                    .with_children(|field| {
                        field.spawn((
                            NicknameText,
                            Text::new("Nickname"),
                            TextFont {
                                font_size: FontSize::Px(22.0),
                                ..default()
                            },
                        ));
                    });
                panel
                    .spawn(Node {
                        width: percent(100),
                        flex_direction: FlexDirection::Row,
                        column_gap: px(6),
                        ..default()
                    })
                    .with_children(|row| {
                        for index in 0..PALETTE.len() {
                            let [r, g, b] = PlayerColor(index as u8).rgb();
                            row.spawn((
                                Button,
                                ColorChoice(index as u8),
                                Node {
                                    flex_basis: px(0),
                                    flex_grow: 1.0,
                                    height: px(38),
                                    border: UiRect::all(px(3)),
                                    align_items: AlignItems::Center,
                                    justify_content: JustifyContent::Center,
                                    ..default()
                                },
                                BackgroundColor(Color::srgb(r, g, b)),
                                BorderColor::all(if index == 0 {
                                    Color::WHITE
                                } else {
                                    Color::NONE
                                }),
                            ))
                            .with_children(|swatch| {
                                swatch.spawn((
                                    OccupiedMark(index as u8),
                                    Text::new(""),
                                    TextFont {
                                        font_size: FontSize::Px(20.0),
                                        ..default()
                                    },
                                    TextColor(Color::WHITE),
                                ));
                            });
                        }
                    });
                panel
                    .spawn((
                        Button,
                        crate::character_menu::OpenCharacters,
                        Node {
                            min_height: px(46),
                            padding: UiRect::all(px(12)),
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::Center,
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.09, 0.16, 0.21)),
                    ))
                    .with_children(|button| {
                        button.spawn((
                            crate::character_menu::SelectedCharacterLabel,
                            Text::new("Choose character  ›"),
                            TextFont {
                                font_size: FontSize::Px(18.0),
                                ..default()
                            },
                        ));
                    });
                panel
                    .spawn((
                        Button,
                        PlayButton,
                        Node {
                            min_height: px(54),
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::Center,
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.12, 0.4, 0.46)),
                    ))
                    .with_children(|button| {
                        button.spawn((
                            PlayLabel,
                            Text::new("Join match"),
                            TextFont {
                                font_size: FontSize::Px(22.0),
                                ..default()
                            },
                        ));
                    });
                panel.spawn((
                    StatusText,
                    Node {
                        display: Display::None,
                        ..default()
                    },
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(16.0),
                        ..default()
                    },
                    TextColor(Color::srgb(1.0, 0.65, 0.5)),
                ));
                panel.spawn(menu_button(
                    "Back",
                    NavigateTo(TitlePage::Main),
                    Color::srgb(0.09, 0.16, 0.21),
                ));
            });
            crate::player_settings::spawn_panel(root);
        });
}

pub(crate) fn menu_button(
    label: &'static str,
    action: impl Component,
    color: Color,
) -> impl Bundle {
    menu_button_with_label(action, color, Text::new(label))
}

pub(crate) fn menu_button_with_label(
    action: impl Component,
    color: Color,
    label: impl Bundle,
) -> impl Bundle {
    (
        Button,
        action,
        MenuButtonColor(color),
        Node {
            width: percent(100),
            min_height: px(48),
            align_items: AlignItems::Center,
            padding: UiRect::horizontal(px(16)),
            ..default()
        },
        BackgroundColor(color),
        children![(label, TextFont::from_font_size(FontSize::Px(18.0)))],
    )
}

fn highlight_menu_buttons(
    mut buttons: Query<
        (&Interaction, &MenuButtonColor, &mut BackgroundColor),
        Changed<Interaction>,
    >,
) {
    for (interaction, base, mut background) in &mut buttons {
        background.0 = match interaction {
            Interaction::None => base.0,
            Interaction::Hovered => base.0.mix(&Color::WHITE, 0.12),
            Interaction::Pressed => base.0.mix(&Color::WHITE, 0.22),
        };
    }
}

fn navigate(
    mut draft: ResMut<NicknameDraft>,
    session: Res<Session>,
    loading: Res<crate::loading::LoadingProgress>,
    characters: Res<crate::character_menu::CharacterMenu>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Query<(&Interaction, &NavigateTo), Changed<Interaction>>,
) {
    if session.phase != SessionPhase::Title || loading.percent != 100 || characters.open {
        return;
    }
    if let Some((_, destination)) = buttons
        .iter()
        .find(|(interaction, _)| **interaction == Interaction::Pressed)
    {
        draft.page = destination.0;
    } else if draft.page == TitlePage::Main
        && keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter])
    {
        draft.page = TitlePage::Setup;
    }
}

fn edit(
    mut commands: Commands,
    mut draft: ResMut<NicknameDraft>,
    mut session: ResMut<Session>,
    loading: Res<crate::loading::LoadingProgress>,
    characters: Res<crate::character_menu::CharacterMenu>,
    mut keyboard: MessageReader<KeyboardInput>,
    mut ime: MessageReader<Ime>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Query<&Interaction, (Changed<Interaction>, With<PlayButton>)>,
    choices: Query<(&Interaction, &ColorChoice), Changed<Interaction>>,
    colors: Query<
        &PlayerColor,
        (
            With<PlayerId>,
            Without<boltrunner_shared::protocol::BotPlayer>,
        ),
    >,
) {
    if session.phase != SessionPhase::Title
        || loading.percent != 100
        || characters.open
        || draft.page != TitlePage::Setup
    {
        keyboard.clear();
        ime.clear();
        if draft.composing {
            draft.composing = false;
        }
        return;
    }
    let occupied = occupied_colors(&colors);
    for (interaction, choice) in &choices {
        if *interaction == Interaction::Pressed && occupied & (1 << choice.0) == 0 {
            draft.color = choice.0;
            draft.error = None;
            session.error = None;
        }
    }
    if session.lobby_ready && occupied & (1 << draft.color) != 0 {
        if let Some(index) = (0..PALETTE.len()).find(|index| occupied & (1 << index) == 0) {
            draft.color = index as u8;
            session.error = None;
        }
    }
    let mut committed = false;
    for event in ime.read() {
        match event {
            Ime::Preedit { value, .. } => draft.composing = !value.is_empty(),
            Ime::Commit { value, .. } => {
                insert_text(&mut draft, value);
                draft.composing = false;
                committed = true;
            }
            Ime::Disabled { .. } => draft.composing = false,
            _ => (),
        }
    }
    let modifier = keys.any_pressed([
        KeyCode::ControlLeft,
        KeyCode::ControlRight,
        KeyCode::SuperLeft,
        KeyCode::SuperRight,
    ]);
    let mut submit = buttons
        .iter()
        .any(|interaction| *interaction == Interaction::Pressed);
    for event in keyboard.read() {
        if !event.state.is_pressed() || draft.composing {
            continue;
        }
        match &event.logical_key {
            Key::Enter if !event.repeat && !committed => submit = true,
            Key::ArrowLeft | Key::ArrowUp if !modifier => {
                if let Some(color) = next_color(draft.color, occupied, -1) {
                    draft.color = color;
                    draft.error = None;
                    session.error = None;
                }
            }
            Key::ArrowRight | Key::ArrowDown if !modifier => {
                if let Some(color) = next_color(draft.color, occupied, 1) {
                    draft.color = color;
                    draft.error = None;
                    session.error = None;
                }
            }
            Key::Backspace => {
                if draft.selected {
                    draft.value.clear();
                    draft.selected = false;
                } else {
                    draft.value.pop();
                }
                draft.error = None;
                session.error = None;
            }
            Key::Character(value) if modifier && value.eq_ignore_ascii_case("a") => {
                draft.selected = true
            }
            _ if !modifier && !committed => {
                if let Some(text) = &event.text {
                    insert_text(&mut draft, text);
                    session.error = None;
                }
            }
            _ => (),
        }
    }
    if submit && session.lobby_ready {
        if occupied == (1 << PALETTE.len()) - 1 {
            draft.error = Some("All colors are taken. Try again later.".into());
            return;
        }
        match nickname::validate(&draft.value) {
            Ok(nickname) => {
                draft.value = nickname.clone();
                draft.error = None;
                commands.trigger(JoinGame {
                    nickname,
                    color: draft.color,
                });
            }
            Err(error) => draft.error = Some(error.into()),
        }
    }
}

fn occupied_colors(
    colors: &Query<
        &PlayerColor,
        (
            With<PlayerId>,
            Without<boltrunner_shared::protocol::BotPlayer>,
        ),
    >,
) -> u16 {
    colors.iter().fold(0, |mask, color| mask | (1 << color.0))
}

fn next_color(current: u8, occupied: u16, direction: i32) -> Option<u8> {
    (1..=PALETTE.len())
        .map(|offset| {
            (current as i32 + direction * offset as i32).rem_euclid(PALETTE.len() as i32) as u8
        })
        .find(|index| occupied & (1 << index) == 0)
}

fn insert_text(draft: &mut NicknameDraft, text: &str) {
    if text.chars().any(char::is_control) {
        return;
    }
    if draft.selected {
        draft.value.clear();
        draft.selected = false;
    }
    let remaining = MAX_NICKNAME_CHARS.saturating_sub(draft.value.chars().count());
    let overflow = text.chars().count() > remaining;
    draft.value.extend(text.chars().take(remaining));
    draft.error = overflow.then(|| format!("Use at most {MAX_NICKNAME_CHARS} characters."));
}

fn present(
    session: Res<Session>,
    draft: Res<NicknameDraft>,
    mut screen: Single<&mut Node, With<TitleScreen>>,
    mut pages: Query<(&mut Node, &TitlePage), Without<TitleScreen>>,
    mut error_node: Single<&mut Node, (With<StatusText>, Without<TitleScreen>, Without<TitlePage>)>,
    mut swatches: Query<(&ColorChoice, &mut BorderColor, &mut BackgroundColor)>,
    mut texts: Query<(
        &mut Text,
        Has<NicknameText>,
        Has<StatusText>,
        Has<PlayLabel>,
        Option<&OccupiedMark>,
    )>,
    colors: Query<
        &PlayerColor,
        (
            With<PlayerId>,
            Without<boltrunner_shared::protocol::BotPlayer>,
        ),
    >,
    mut windows: Query<&mut Window>,
    mut previous_playing: Local<Option<bool>>,
    mut previous_occupied: Local<u16>,
) {
    let occupied = occupied_colors(&colors);
    if !session.is_changed()
        && !draft.is_changed()
        && *previous_occupied == occupied
        && previous_playing.is_some()
    {
        return;
    }
    *previous_occupied = occupied;
    for (mut node, page) in &mut pages {
        node.display = if *page == draft.page {
            Display::Flex
        } else {
            Display::None
        };
    }
    error_node.display = if draft.error.is_some()
        || session.error.is_some()
        || (!session.lobby_ready && session.phase == SessionPhase::Title)
        || occupied == (1 << PALETTE.len()) - 1
    {
        Display::Flex
    } else {
        Display::None
    };
    for (choice, mut border, mut background) in &mut swatches {
        let [r, g, b] = PlayerColor(choice.0).rgb();
        let taken = occupied & (1 << choice.0) != 0;
        let selected = choice.0 == draft.color;
        *border = BorderColor::all(if selected && !taken {
            Color::WHITE
        } else {
            Color::NONE
        });
        *background = BackgroundColor(if taken {
            Color::srgb(r * 0.35, g * 0.35, b * 0.35)
        } else {
            Color::srgb(r, g, b)
        });
    }
    let playing = session.is_playing();
    screen.display = if playing {
        Display::None
    } else {
        Display::Flex
    };
    if *previous_playing != Some(playing) {
        crate::platform::set_playing(playing);
        for mut window in &mut windows {
            window.ime_enabled = !playing;
        }
        *previous_playing = Some(playing);
    }
    for (mut text, nickname, status, label, mark) in &mut texts {
        if nickname {
            text.0 = if draft.value.is_empty() {
                "Nickname".into()
            } else if draft.selected {
                format!("[{}]", draft.value)
            } else {
                format!("{}|", draft.value)
            };
        } else if status {
            text.0 = draft
                .error
                .as_ref()
                .or(session.error.as_ref())
                .cloned()
                .unwrap_or_else(|| {
                    if !session.lobby_ready && session.phase == SessionPhase::Title {
                        "Connecting to server...".into()
                    } else if occupied == (1 << PALETTE.len()) - 1 {
                        "All colors are taken. Try again later.".into()
                    } else {
                        String::new()
                    }
                });
        } else if label {
            text.0 = if session.phase == SessionPhase::Connecting || !session.lobby_ready {
                "Connecting..."
            } else {
                "Join match"
            }
            .into();
        } else if let Some(mark) = mark {
            text.0 = if occupied & (1 << mark.0) != 0 {
                "X"
            } else {
                ""
            }
            .into();
        }
    }
}

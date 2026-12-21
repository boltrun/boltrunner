use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::title::{NavigateTo, NicknameDraft, TitlePage, menu_button, menu_button_with_label};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Control {
    Forward,
    Backward,
    Left,
    Right,
    Jump,
    Dash,
    Interact,
    Reload,
}

impl Control {
    const ALL: [(Self, &'static str); 8] = [
        (Self::Forward, "Forward"),
        (Self::Backward, "Backward"),
        (Self::Left, "Left"),
        (Self::Right, "Right"),
        (Self::Jump, "Jump"),
        (Self::Dash, "Dash"),
        (Self::Interact, "Interact"),
        (Self::Reload, "Reload"),
    ];
}

#[derive(Resource, Serialize, Deserialize, PartialEq, Eq, Clone)]
pub(crate) struct PlayerSettings {
    bindings: [KeyCode; Control::ALL.len()],
    sensitivity: u16,
    field_of_view: u16,
    pub(crate) invert_y: bool,
}

impl Default for PlayerSettings {
    fn default() -> Self {
        Self {
            bindings: [
                KeyCode::KeyW,
                KeyCode::KeyS,
                KeyCode::KeyA,
                KeyCode::KeyD,
                KeyCode::Space,
                KeyCode::ShiftLeft,
                KeyCode::KeyE,
                KeyCode::KeyR,
            ],
            sensitivity: 100,
            field_of_view: 90,
            invert_y: false,
        }
    }
}

impl PlayerSettings {
    pub(crate) fn load() -> Self {
        let saved = crate::platform::load_player_settings()
            .and_then(|value| serde_json::from_str::<Self>(&value).ok());
        let Some(mut settings) = saved else {
            return Self::default();
        };
        settings.sensitivity = settings.sensitivity.clamp(10, 500);
        settings.field_of_view = settings.field_of_view.clamp(60, 120);
        if settings
            .bindings
            .iter()
            .enumerate()
            .any(|(index, key)| !allowed(*key) || settings.bindings[..index].contains(key))
        {
            settings.bindings = Self::default().bindings;
        }
        settings
    }

    pub(crate) fn sensitivity(&self) -> f32 {
        f32::from(self.sensitivity) * 0.00002
    }

    pub(crate) fn fov(&self) -> f32 {
        f32::from(self.field_of_view)
    }

    fn key(&self, control: Control) -> KeyCode {
        self.bindings[control as usize]
    }

    pub(crate) fn label(&self, control: Control) -> String {
        match self.key(control) {
            KeyCode::ShiftLeft => "Shift".into(),
            KeyCode::ArrowUp => "↑".into(),
            KeyCode::ArrowDown => "↓".into(),
            KeyCode::ArrowLeft => "←".into(),
            KeyCode::ArrowRight => "→".into(),
            key => {
                let name = format!("{key:?}");
                name.strip_prefix("Key").map_or(name.clone(), str::to_owned)
            }
        }
    }

    pub(crate) fn pressed(&self, keys: &ButtonInput<KeyCode>, control: Control) -> bool {
        let key = self.key(control);
        keys.pressed(key) || (key == KeyCode::ShiftLeft && keys.pressed(KeyCode::ShiftRight))
    }

    pub(crate) fn just_pressed(&self, keys: &ButtonInput<KeyCode>, control: Control) -> bool {
        let key = self.key(control);
        keys.just_pressed(key)
            || (key == KeyCode::ShiftLeft && keys.just_pressed(KeyCode::ShiftRight))
    }

    fn bind(&mut self, control: Control, key: KeyCode) {
        let target = control as usize;
        if let Some(other) = self.bindings.iter().position(|binding| *binding == key) {
            self.bindings.swap(target, other);
        } else {
            self.bindings[target] = key;
        }
    }
}

fn allowed(key: KeyCode) -> bool {
    (KeyCode::KeyA..=KeyCode::KeyZ).contains(&key)
        || matches!(
            key,
            KeyCode::ArrowUp
                | KeyCode::ArrowDown
                | KeyCode::ArrowLeft
                | KeyCode::ArrowRight
                | KeyCode::Space
                | KeyCode::ShiftLeft
        )
}

#[derive(Component, Clone, Copy)]
pub(crate) enum SettingAction {
    Bind(Control),
    Sensitivity(i16),
    FieldOfView(i16),
    InvertY,
    Reset,
}

#[derive(Component)]
pub(crate) enum SettingText {
    Binding(Control, &'static str),
    Sensitivity,
    FieldOfView,
    InvertY,
    Status,
}

const BUTTON: Color = Color::srgb(0.09, 0.16, 0.21);

pub(crate) fn spawn_panel(parent: &mut ChildSpawnerCommands) {
    parent
        .spawn((
            TitlePage::Settings,
            Node {
                display: Display::None,
                width: px(480),
                max_width: percent(100),
                flex_direction: FlexDirection::Column,
                row_gap: px(8),
                ..default()
            },
        ))
        .with_children(|panel| {
            panel.spawn((
                Text::new("Settings"),
                TextFont::from_font_size(FontSize::Px(28.0)),
            ));
            setting_row(panel, SettingText::Sensitivity, SettingAction::Sensitivity);
            setting_row(panel, SettingText::FieldOfView, SettingAction::FieldOfView);
            panel.spawn(menu_button_with_label(
                SettingAction::InvertY,
                BUTTON,
                (Text::new(""), SettingText::InvertY),
            ));
            panel
                .spawn((Node {
                    display: Display::Grid,
                    grid_template_columns: RepeatedGridTrack::flex(2, 1.0),
                    column_gap: px(8),
                    row_gap: px(6),
                    ..default()
                },))
                .with_children(|grid| {
                    for (control, title) in Control::ALL {
                        grid.spawn(menu_button_with_label(
                            SettingAction::Bind(control),
                            BUTTON,
                            (Text::new(""), SettingText::Binding(control, title)),
                        ));
                    }
                });
            panel.spawn((Text::new(""), SettingText::Status));
            panel
                .spawn(Node {
                    column_gap: px(8),
                    ..default()
                })
                .with_children(|row| {
                    row.spawn(menu_button("Reset defaults", SettingAction::Reset, BUTTON));
                    row.spawn(menu_button("Back", NavigateTo(TitlePage::Main), BUTTON));
                });
        });
}

fn setting_row(
    parent: &mut ChildSpawnerCommands,
    label: SettingText,
    action: fn(i16) -> SettingAction,
) {
    parent
        .spawn(Node {
            width: percent(100),
            column_gap: px(8),
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|row| {
            row.spawn((
                Text::new(""),
                label,
                Node {
                    flex_grow: 1.0,
                    ..default()
                },
            ));
            for (text, delta) in [("−", -1), ("+", 1)] {
                row.spawn((
                    Button,
                    action(delta),
                    Node {
                        width: px(42),
                        height: px(38),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    BackgroundColor(BUTTON),
                    children![(
                        Text::new(text),
                        TextFont::from_font_size(FontSize::Px(18.0))
                    )],
                ));
            }
        });
}

pub(crate) fn edit(
    title: Res<NicknameDraft>,
    mut settings: ResMut<PlayerSettings>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Query<(&Interaction, &SettingAction), Changed<Interaction>>,
    mut texts: Query<(&SettingText, &mut Text)>,
    mut capturing: Local<Option<Control>>,
    mut status: Local<&'static str>,
) {
    if title.page != TitlePage::Settings {
        *capturing = None;
        return;
    }
    let previous = settings.clone();
    let previous_capture = *capturing;
    let previous_status = *status;
    if let Some((_, action)) = buttons
        .iter()
        .find(|(state, _)| **state == Interaction::Pressed)
    {
        *capturing = None;
        *status = "";
        match *action {
            SettingAction::Bind(control) => *capturing = Some(control),
            SettingAction::Sensitivity(step) => {
                settings.sensitivity =
                    (settings.sensitivity as i16 + step * 10).clamp(10, 500) as u16;
            }
            SettingAction::FieldOfView(step) => {
                settings.field_of_view =
                    (settings.field_of_view as i16 + step * 5).clamp(60, 120) as u16;
            }
            SettingAction::InvertY => settings.invert_y = !settings.invert_y,
            SettingAction::Reset => *settings = PlayerSettings::default(),
        }
    } else if let Some(control) = *capturing {
        if keys.just_pressed(KeyCode::Escape) {
            *capturing = None;
            *status = "";
        } else if let Some(key) = keys.get_just_pressed().copied().next() {
            let key = if key == KeyCode::ShiftRight {
                KeyCode::ShiftLeft
            } else {
                key
            };
            if allowed(key) {
                settings.bind(control, key);
                *capturing = None;
                *status = "";
            } else {
                *status = "Use a letter, arrow, Space or Shift.";
            }
        }
    }
    if *settings != previous {
        let saved = serde_json::to_string(&*settings)
            .is_ok_and(|value| crate::platform::save_player_settings(&value));
        if !saved {
            *status = "Settings could not be saved.";
        }
    }
    if !title.is_changed()
        && *settings == previous
        && *capturing == previous_capture
        && *status == previous_status
    {
        return;
    }
    for (label, mut text) in &mut texts {
        let value = match *label {
            SettingText::Binding(control, title) if *capturing == Some(control) => {
                format!("{title}: press a key")
            }
            SettingText::Binding(control, title) => format!("{title}: {}", settings.label(control)),
            SettingText::Sensitivity => format!("Mouse sensitivity: {}%", settings.sensitivity),
            SettingText::FieldOfView => format!("Field of view: {}°", settings.field_of_view),
            SettingText::InvertY => format!(
                "Invert mouse Y: {}",
                if settings.invert_y { "On" } else { "Off" }
            ),
            SettingText::Status => (*status).into(),
        };
        if text.0 != value {
            text.0 = value;
        }
    }
}

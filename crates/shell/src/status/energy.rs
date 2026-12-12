use super::*;
use crate::ui::{cp_button, ink_asset, popup_frame, section_title, shell_tooltip};
use serde_json::Value;
use std::process::Command;

fn summary() -> String {
    let b = battery();
    if !b.available() {
        return "Power options".into();
    }
    let status = if b.on_battery() {
        "On battery"
    } else if b.charging() && b.percentage() < 100.0 {
        "Charging"
    } else {
        "Plugged in"
    };
    format!("{status} · {:.0}%", b.percentage())
}

pub(super) fn icon(output: &str) -> Div {
    let opener = output.to_owned();
    let name = opener.clone();
    let enabled = memo(|| crate::settings::settings().with(|s| s.power_panel));
    effect(move || {
        if !enabled.get() {
            super::close(Panel::Energy)
        }
    });
    let cell = bar_cell(icon_width, 2.0, move || is_open(&name, Panel::Energy))
        .dyn_style(move |s| if enabled.get() { s } else { s.hidden() })
        .child(bar_picture(|| ink_asset("power.svg"), 0.0))
        .on_click(move |e| click_or_settings(e, &opener, Panel::Energy, settings))
        .child(panel_popup(output, Panel::Energy, Align::Center, panel));
    shell_tooltip(cell, untrack(|| away_from_bar(Align::Center)), summary)
}

fn settings() {
    super::close(Panel::Energy);
    crate::control_panel::open_page("notifications");
}

const SERVICE: &str = "org.freedesktop.UPower.PowerProfiles";
const PATH: &str = "/org/freedesktop/UPower/PowerProfiles";

fn profile_call(method: &str, args: &[&str]) -> Result<Value, String> {
    let out = Command::new("busctl")
        .args([
            "--system",
            "--timeout=4s",
            "--json=short",
            method,
            SERVICE,
            PATH,
            SERVICE,
        ])
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().into());
    }
    if method == "set-property" {
        return Ok(Value::Null);
    }
    serde_json::from_slice::<Value>(&out.stdout)
        .map(|v| v["data"].clone())
        .map_err(|e| e.to_string())
}

fn profiles() -> Div {
    let active = signal(String::new());
    let choices = signal(Vec::<String>::new());
    let message = signal(String::new());
    let owner = Owner::current();
    crate::background::off_thread(
        || {
            let list = profile_call("get-property", &["Profiles"]).ok()?;
            let current = profile_call("get-property", &["ActiveProfile"]).ok()?;
            let names = list
                .as_array()?
                .iter()
                .filter_map(|row| row["Profile"]["data"].as_str().map(String::from))
                .collect::<Vec<_>>();
            Some((names, current.as_str()?.to_owned()))
        },
        move |result| {
            if let Some((names, current)) = result {
                choices.set(names);
                active.set(current);
            }
        },
    );
    div()
        .flex()
        .flex_col()
        .gap(6.0)
        .child(dyn_view(move || {
            let mut list = div().flex().flex_col().gap(5.0);
            for name in choices.get() {
                let id = name.clone();
                let label = match name.as_str() {
                    "power-saver" => "Power saver",
                    "balanced" => "Balanced",
                    "performance" => "Performance",
                    _ => &name,
                }
                .to_owned();
                list = list.child(cp_button(
                    move || {
                        if active.get() == id {
                            format!("✓ {label}")
                        } else {
                            label.clone()
                        }
                    },
                    move || {
                        if !message.get_untracked().is_empty() {
                            message.set(String::new());
                        }
                        let name = name.clone();
                        crate::background::off_thread_in(
                            owner,
                            move || {
                                profile_call("set-property", &["ActiveProfile", "s", &name])?;
                                profile_call("get-property", &["ActiveProfile"])
                            },
                            move |result| match result {
                                Ok(v) => active.set(v.as_str().unwrap_or_default().into()),
                                Err(e) => message.set(e),
                            },
                        );
                    },
                ));
            }
            list
        }))
        .child(show(
            move || !message.with(String::is_empty),
            move || crate::control_panel::note_text(move || message.get()),
        ))
}

fn panel() -> Div {
    popup_frame()
        .w(274.0)
        .child(
            div()
                .flex()
                .flex_col()
                .p(12.0)
                .gap(8.0)
                .child(section_title("Power options"))
                .child(show(
                    || battery().available(),
                    || {
                        div()
                            .flex()
                            .flex_col()
                            .gap(6.0)
                            .child(body_text(summary, || scheme().text))
                            .child(crate::control_panel::note_text(|| {
                                let b = battery();
                                let time = if b.on_battery() {
                                    b.time_to_empty()
                                } else {
                                    b.time_to_full()
                                };
                                let mut info = format!(
                                    "{:.1} Wh / {:.1} Wh · {:.1} W",
                                    b.energy(),
                                    b.energy_full(),
                                    b.energy_rate()
                                );
                                if let Some(t) = time {
                                    let mins = t.as_secs() / 60;
                                    let status = if b.on_battery() {
                                        "remaining"
                                    } else {
                                        "until full"
                                    };
                                    info.push_str(&format!(
                                        "\n{} h {} min {status}",
                                        mins / 60,
                                        mins % 60
                                    ));
                                }
                                if let Some(health) = b.health() {
                                    info.push_str(&format!("\nBattery health: {health:.0}%"));
                                }
                                info
                            }))
                    },
                ))
                .child(profiles())
                .child(cp_button("Sleep", || {
                    super::close(Panel::Energy);
                    crate::power::run_power("sleep");
                })),
        )
        .child(footer(
            32.0,
            true,
            panel_link("Notification area settings", false, settings),
        ))
}

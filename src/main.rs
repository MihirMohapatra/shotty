use eframe::egui;
use std::sync::mpsc;
use tray_icon::{TrayIconBuilder, menu::Menu};
use xcap::Monitor;
use arboard::Clipboard;
use chrono::Local;
use std::path::PathBuf;
use rfd::FileDialog;

#[derive(PartialEq)]
#[allow(dead_code)]
enum CaptureMode {
    Fullscreen,
    Region,
}

const ACCENT: egui::Color32 = egui::Color32::from_rgb(70, 130, 255);

struct PendingCapture {
    image: xcap::image::DynamicImage,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
}

struct ShottyApp {
    status: String,
    rx: mpsc::Receiver<String>,
    region_active: bool,
    stored_screenshot: Option<xcap::image::DynamicImage>,
    overlay_start: Option<egui::Pos2>,
    overlay_end: Option<egui::Pos2>,
    pending: Option<PendingCapture>,
}

impl ShottyApp {
    fn new(rx: mpsc::Receiver<String>) -> Self {
        Self {
            status: "Ready".to_string(),
            rx,
            region_active: false,
            stored_screenshot: None,
            overlay_start: None,
            overlay_end: None,
            pending: None,
        }
    }
}

impl eframe::App for ShottyApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Ok(msg) = self.rx.try_recv() {
            self.status = msg;
        }

        
        if self.region_active {
            let screen_rect = ctx.screen_rect();

            egui::CentralPanel::default()
                .frame(egui::Frame::none())
                .show(ctx, |ui| {
                    let painter = ui.painter();

                    // Subtle darken so user can see the desktop through it
                    painter.rect_filled(screen_rect, 0.0, egui::Color32::from_black_alpha(40));

                    let response = ui.interact(screen_rect, ui.next_auto_id(), egui::Sense::drag());

                    if response.drag_started() {
                        self.overlay_start = response.hover_pos();
                        self.overlay_end = response.hover_pos();
                    }
                    if response.dragged() {
                        self.overlay_end = response.hover_pos();
                    }

                    if let (Some(start), Some(end)) = (self.overlay_start, self.overlay_end) {
                        let rect = egui::Rect::from_two_pos(start, end);
                        // Clear the darken inside the selection
                        painter.rect_filled(rect, 0.0, egui::Color32::from_black_alpha(0));
                        painter.rect_stroke(rect, 2.0, egui::Stroke::new(3.0, ACCENT));

                        let pw = ((start.x - end.x).abs() * ctx.pixels_per_point()) as u32;
                        let ph = ((start.y - end.y).abs() * ctx.pixels_per_point()) as u32;
                        let label = format!("{} × {}", pw, ph);
                        painter.text(
                            egui::pos2(rect.min.x + 8.0, rect.min.y - 20.0),
                            egui::Align2::LEFT_BOTTOM,
                            label,
                            egui::FontId::monospace(14.0),
                            egui::Color32::WHITE,
                        );

                        for &corner in &[rect.left_top(), rect.right_top(), rect.left_bottom(), rect.right_bottom()] {
                            painter.circle_filled(corner, 4.0, ACCENT);
                        }
                    }

                    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(true));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Transparent(false));
                        self.region_active = false;
                        self.overlay_start = None;
                        self.overlay_end = None;
                        self.stored_screenshot = None;
                        self.status = "region cancelled".to_string();
                    }

                    if response.drag_stopped() {
                        if let (Some(start), Some(end)) = (self.overlay_start, self.overlay_end) {
                            let pp = ctx.pixels_per_point();
                            let px = (start.x.min(end.x) * pp) as u32;
                            let py = (start.y.min(end.y) * pp) as u32;
                            let pw = ((start.x - end.x).abs() * pp).max(10.0) as u32;
                            let ph = ((start.y - end.y).abs() * pp).max(10.0) as u32;

                            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
                            ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(true));
                            ctx.send_viewport_cmd(egui::ViewportCommand::Transparent(false));

                            if let Some(image) = self.stored_screenshot.take() {
                                self.pending = Some(PendingCapture { image, x: px, y: py, w: pw, h: ph });
                            }
                            self.region_active = false;
                            self.overlay_start = None;
                            self.overlay_end = None;
                        }
                    }
                });

            return;
        }

        // Process pending region capture (window is restored by now)
        if let Some(p) = self.pending.take() {
            match save_region_screenshot(p.image, p.x, p.y, p.w, p.h) {
                Ok(path) => self.status = format!("region saved\n{}", path),
                Err(e) => self.status = format!("error: {}", e),
            }
        }

        egui::CentralPanel::default()
            .frame(egui::Frame {
                fill: ctx.style().visuals.window_fill(),
                ..Default::default()
            })
            .show(ctx, |ui| {
                egui::Frame::none()
                    .inner_margin(egui::Margin::symmetric(24.0, 20.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("shotty")
                                    .size(22.0)
                                    .color(ACCENT)
                                    .strong(),
                            );
                            ui.label(
                                egui::RichText::new("screenshot tool")
                                    .size(13.0)
                                    .color(egui::Color32::GRAY),
                            );
                        });

                        ui.add_space(24.0);

                        let card_frame = egui::Frame {
                            fill: ctx.style().visuals.faint_bg_color,
                            rounding: 8.0.into(),
                            stroke: egui::Stroke::new(1.0, ctx.style().visuals.window_stroke().color.gamma_multiply(0.4)),
                            inner_margin: egui::Margin::symmetric(16.0, 14.0),
                            ..Default::default()
                        };

                        card_frame.show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("Full Screen").size(15.0).strong());
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    capture_button(ui, ACCENT, "Capture", |_| {
                                        match capture_all_monitors() {
                                            Ok(image) => {
                                                let default_name = format!("shotty_{}.png", Local::now().format("%Y-%m-%d_%H-%M-%S"));
                                                let pictures = dirs::picture_dir().unwrap_or_else(|| PathBuf::from("."));
                                                if let Some(path) = FileDialog::new()
                                                    .set_title("Save Screenshot")
                                                    .set_directory(&pictures)
                                                    .set_file_name(&default_name)
                                                    .add_filter("PNG Image", &["png"])
                                                    .save_file()
                                                {
                                                    match save_and_copy(&image, &path) {
                                                        Ok(p) => self.status = format!("saved + copied\n{}", p),
                                                        Err(e) => self.status = format!("error: {}", e),
                                                    }
                                                } else {
                                                    copy_to_clipboard(&image);
                                                    self.status = "save cancelled · copied to clipboard".to_string();
                                                }
                                            }
                                            Err(e) => self.status = format!("error: {}", e),
                                        }
                                    });
                                });
                            });
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new("Capture all monitors")
                                    .size(12.0)
                                    .color(egui::Color32::GRAY),
                            );
                        });

                        ui.add_space(10.0);

                        card_frame.show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("Region").size(15.0).strong());
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    capture_button(ui, ACCENT, "Select", |_| {
                                        self.start_region_capture(ctx);
                                    });
                                });
                            });
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new("Drag to select a custom area")
                                    .size(12.0)
                                    .color(egui::Color32::GRAY),
                            );
                        });

                        ui.add_space(20.0);

                        egui::Frame {
                            fill: egui::Color32::from_rgb(20, 20, 30),
                            rounding: 6.0.into(),
                            stroke: egui::Stroke::new(1.0, egui::Color32::from_rgb(40, 40, 50)),
                            inner_margin: egui::Margin::symmetric(14.0, 12.0),
                            ..Default::default()
                        }
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new("status")
                                        .size(10.0)
                                        .color(egui::Color32::GRAY)
                                        .monospace(),
                                );
                            });
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(&self.status)
                                    .size(12.0)
                                    .color(egui::Color32::from_rgb(180, 190, 200))
                                    .monospace(),
                            );
                        });

                        ui.add_space(16.0);

                        ui.horizontal(|ui| {
                            ui.add(egui::Label::new(
                                egui::RichText::new("shortcuts")
                                    .size(10.0)
                                    .color(egui::Color32::GRAY),
                            ));
                        });
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            badge(ui, "PrtSc");
                            ui.label(egui::RichText::new("Full screen").size(11.0).color(egui::Color32::GRAY));
                            ui.add_space(16.0);
                            badge(ui, "Ctrl+PrtSc");
                            ui.label(egui::RichText::new("Region").size(11.0).color(egui::Color32::GRAY));
                        });
                    });
            });
    }
}

fn badge(ui: &mut egui::Ui, text: &str) {
    egui::Frame {
        fill: egui::Color32::from_rgb(30, 30, 40),
        rounding: 4.0.into(),
        inner_margin: egui::Margin::symmetric(6.0, 2.0),
        ..Default::default()
    }
    .show(ui, |ui| {
        ui.label(
            egui::RichText::new(text)
                .size(10.0)
                .color(egui::Color32::from_rgb(140, 150, 200))
                .monospace(),
        );
    });
}

fn capture_button(ui: &mut egui::Ui, color: egui::Color32, label: &str, on_click: impl FnOnce(&mut egui::Ui)) {
    let button = egui::Button::new(
        egui::RichText::new(label).size(13.0).color(color).strong(),
    )
    .fill(color.gamma_multiply(0.2))
    .stroke(egui::Stroke::new(1.0, color.gamma_multiply(0.5)));

    if ui.add(button).clicked() {
        on_click(ui);
    }
}

impl ShottyApp {
    fn start_region_capture(&mut self, ctx: &egui::Context) {
        match capture_screenshot() {
            Ok(img) => self.stored_screenshot = Some(img),
            Err(e) => {
                self.status = format!("error: {}", e);
                return;
            }
        }
        self.overlay_start = None;
        self.overlay_end = None;
        self.region_active = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Transparent(true));
    }
}

fn capture_screenshot() -> Result<xcap::image::DynamicImage, String> {
    let monitors = Monitor::all().map_err(|e| e.to_string())?;
    let primary = monitors.first().ok_or("No monitor")?;
    let image = primary.capture_image().map_err(|e| e.to_string())?;
    Ok(xcap::image::DynamicImage::ImageRgba8(image))
}

fn capture_all_monitors() -> Result<xcap::image::DynamicImage, String> {
    let monitors = Monitor::all().map_err(|e| e.to_string())?;
    if monitors.is_empty() {
        return Err("No monitor found".to_string());
    }

    let min_x = monitors.iter().map(|m| m.x()).min().unwrap();
    let min_y = monitors.iter().map(|m| m.y()).min().unwrap();
    let max_x = monitors.iter().map(|m| m.x() + m.width() as i32).max().unwrap();
    let max_y = monitors.iter().map(|m| m.y() + m.height() as i32).max().unwrap();

    let total_w = (max_x - min_x) as u32;
    let total_h = (max_y - min_y) as u32;

    use xcap::image::imageops;
    let mut canvas = xcap::image::RgbaImage::new(total_w, total_h);

    for mon in &monitors {
        let img = mon.capture_image().map_err(|e| e.to_string())?;
        let x = (mon.x() - min_x) as i64;
        let y = (mon.y() - min_y) as i64;
        imageops::overlay(&mut canvas, &img, x, y);
    }

    Ok(xcap::image::DynamicImage::ImageRgba8(canvas))
}

fn save_region_screenshot(mut image: xcap::image::DynamicImage, x: u32, y: u32, width: u32, height: u32) -> Result<String, String> {
    let cropped = image.crop(x, y, width, height);

    let default_name = format!("shotty_{}.png", Local::now().format("%Y-%m-%d_%H-%M-%S"));
    let pictures = dirs::picture_dir().unwrap_or_else(|| PathBuf::from("."));

    let path = FileDialog::new()
        .set_title("Save Region Screenshot")
        .set_directory(&pictures)
        .set_file_name(&default_name)
        .add_filter("PNG Image", &["png"])
        .save_file()
        .ok_or("Save cancelled")?;

    save_and_copy(&cropped, &path)?;
    Ok(path.to_string_lossy().to_string())
}

fn save_and_copy(image: &xcap::image::DynamicImage, path: &PathBuf) -> Result<String, String> {
    image.save(path).map_err(|e| e.to_string())?;
    copy_to_clipboard(image);
    Ok(path.to_string_lossy().to_string())
}

fn copy_to_clipboard(image: &xcap::image::DynamicImage) {
    if let Ok(mut clipboard) = Clipboard::new() {
        let _ = clipboard.set_image(arboard::ImageData {
            width: image.width() as usize,
            height: image.height() as usize,
            bytes: std::borrow::Cow::Owned(image.to_rgba8().to_vec()),
        });
    }
}

#[allow(dead_code)]
fn setup_tray(_tx: mpsc::Sender<String>) -> tray_icon::TrayIcon {
    let menu = Menu::new();
    let _ = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("Shotty")
        .build();
    // Tray menu can be expanded later
    unreachable!() // Placeholder - tray setup needs more work
}

fn load_icon() -> egui::IconData {
    let icon_bytes = include_bytes!("shotty-icon.png");
    let image = image::load_from_memory(icon_bytes).expect("Failed to load icon");
    let rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    egui::IconData {
        rgba: rgba.into_vec(),
        width,
        height,
    }
}

fn main() -> eframe::Result {
    let (_tx, rx) = mpsc::channel();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([380.0, 320.0])
            .with_resizable(false)
            .with_icon(load_icon())
            .with_transparent(true),
        ..Default::default()
    };

    eframe::run_native(
        "Shotty",
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            Ok(Box::new(ShottyApp::new(rx)))
        }),
    )
}
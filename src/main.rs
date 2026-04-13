#![no_std]
#![no_main]
#![feature(impl_trait_in_assoc_type)]

esp_bootloader_esp_idf::esp_app_desc!();

use esp_hal::timer::timg::TimerGroup;
use esp_hal::interrupt::software::SoftwareInterruptControl;
use embassy_executor::Spawner;
use embassy_time::{Duration, Timer};
use embedded_graphics::{
    mono_font::{
        MonoTextStyle,
        ascii::{FONT_6X12, FONT_10X20},
    },
    pixelcolor::Rgb565,
    prelude::*,
    primitives::{Circle, PrimitiveStyle, Rectangle},
    text::{Alignment, Text},
};
use esp_backtrace as _;
use esp_hal::{
    clock::CpuClock,
    gpio::{Level, Output, OutputConfig},
    lcd_cam::lcd::i8080::{Config as I80Config, I8080},
    lcd_cam::LcdCam,
    peripherals::Peripherals,
    time::Rate,
};
use esp_println::println;
use mipidsi::{interface::ParallelInterface, Builder, models::ST7789, options::{ColorInversion, ColorOrder, Orientation}};

const SCREEN_W: usize = 170;
const SCREEN_H: usize = 320;

#[esp_rtos::main]
async fn main(spawner: Spawner) {
    println!("Embassy T-Display S3 clock demo starting!");

    let config = esp_hal::Config::default().with_cpu_clock(CpuClock::max());
    let peripherals = esp_hal::init(config);

    let _lcd_power = Output::new(peripherals.GPIO15, Level::High, OutputConfig::default());
    println!("LCD power enabled (GPIO15) - CRITICAL for battery operation");

    let _backlight = Output::new(peripherals.GPIO38, Level::High, OutputConfig::default());
    println!("Backlight on (GPIO38)");

    let rst = Output::new(peripherals.GPIO5, Level::High, OutputConfig::default());
    let dc = Output::new(peripherals.GPIO7, Level::High, OutputConfig::default());
    let cs = Output::new(peripherals.GPIO6, Level::High, OutputConfig::default());
    let wr = Output::new(peripherals.GPIO8, Level::High, OutputConfig::default());
    let _rd = Output::new(peripherals.GPIO9, Level::High, OutputConfig::default());

    println!("Control pins: CS=GPIO6, DC=GPIO7, WR=GPIO8, RD=GPIO9, RST=GPIO5");

    let d0 = Output::new(peripherals.GPIO39, Level::High, OutputConfig::default());
    let d1 = Output::new(peripherals.GPIO40, Level::High, OutputConfig::default());
    let d2 = Output::new(peripherals.GPIO41, Level::High, OutputConfig::default());
    let d3 = Output::new(peripherals.GPIO42, Level::High, OutputConfig::default());
    let d4 = Output::new(peripherals.GPIO45, Level::High, OutputConfig::default());
    let d5 = Output::new(peripherals.GPIO46, Level::High, OutputConfig::default());
    let d6 = Output::new(peripherals.GPIO47, Level::High, OutputConfig::default());
    let d7 = Output::new(peripherals.GPIO48, Level::High, OutputConfig::default());

    println!("Data pins: D0-D7 = GPIO 39,40,41,42,45,46,47,48");

    let bus = mipidsi::interface::Generic8BitBus::new((
        d0, d1, d2, d3, d4, d5, d6, d7,
    ));

    let di = ParallelInterface::new(bus, dc, wr);

    let lcd_cam = LcdCam::new(peripherals.LCD_CAM);

    let i80_config = I80Config::default()
        .with_frequency(Rate::from_mhz(20));

    let mut i8080 = I8080::new(
        lcd_cam.lcd,
        peripherals.DMA_CH0,
        i80_config,
    );

    let mut display = Builder::new(ST7789, di)
        .reset_pin(rst)
        .display_size(SCREEN_W as u16, SCREEN_H as u16)
        .color_order(ColorOrder::Bgr)
        .invert_colors(ColorInversion::Inverted)
        .orientation(Orientation::default().flip_vertical())
        .init(&mut esp_hal::delay::Delay::new())
        .expect("Failed to init display");

    println!("Display initialized: {}x{}", SCREEN_W, SCREEN_H);

    display
        .fill_solid(&display.bounding_box(), Rgb565::new(0, 0, 31))
        .expect("Failed to clear display");

    let title_style = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
    let small_style = MonoTextStyle::new(&FONT_6X12, Rgb565::new(200, 200, 200));
    let time_style = MonoTextStyle::new(&FONT_10X20, Rgb565::new(0, 255, 0));
    let fill_style = PrimitiveStyle::with_fill(Rgb565::new(0, 0, 48));
    let border_style = PrimitiveStyle::with_stroke(Rgb565::new(100, 100, 255), 2);
    let circle_style = PrimitiveStyle::with_fill(Rgb565::new(255, 0, 0));

    let cx = SCREEN_W / 2;
    let mut frame = 0u32;
    let start_time = embassy_time::Instant::now();

    println!("Starting clock display loop...");

    loop {
        Timer::after(Duration::from_millis(50)).await;

        frame += 1;

        Text::with_alignment(
            "T-Display S3",
            Point::new(cx as i32, 25),
            title_style,
            Alignment::Center,
        )
        .draw(&mut display)
        .expect("Title draw failed");

        Text::with_alignment(
            "Clock Dashboard",
            Point::new(cx as i32, 50),
            small_style,
            Alignment::Center,
        )
        .draw(&mut display)
        .expect("Subtitle draw failed");

        let uptime = embassy_time::Instant::now().duration_since(start_time);
        let uptime_ms = uptime.as_millis();
        let seconds = uptime.as_secs();
        let total_minutes = seconds / 60;
        let hours = total_minutes / 60;
        let minutes = total_minutes % 60;
        let secs = seconds % 60;

        Text::with_alignment(
            "Clock running",
            Point::new(cx as i32, 100),
            time_style,
            Alignment::Center,
        )
        .draw(&mut display)
        .expect("Time draw failed");

        Text::with_alignment(
            "Animation active",
            Point::new(cx as i32, 130),
            small_style,
            Alignment::Center,
        )
        .draw(&mut display)
        .expect("Uptime draw failed");

        Text::with_alignment(
            "FPS: 20",
            Point::new(cx as i32, 150),
            small_style,
            Alignment::Center,
        )
        .draw(&mut display)
        .expect("FPS draw failed");

        let panel_y = 180;
        Rectangle::new(Point::new(10, panel_y), Size::new(SCREEN_W as u32 - 20, 120))
            .into_styled(fill_style)
            .draw(&mut display)
            .expect("Panel fill failed");

        Rectangle::new(Point::new(10, panel_y), Size::new(SCREEN_W as u32 - 20, 120))
            .into_styled(border_style)
            .draw(&mut display)
            .expect("Panel border failed");

        Text::new("Status:", Point::new(20, panel_y + 10), small_style)
            .draw(&mut display)
            .expect("Status label failed");

        Text::new("CPU: ESP32-S3", Point::new(20, panel_y + 30), small_style)
            .draw(&mut display)
            .expect("CPU label failed");

        Text::new("Display: ST7789", Point::new(20, panel_y + 50), small_style)
            .draw(&mut display)
            .expect("Display label failed");

        Text::new("Interface: I8080", Point::new(20, panel_y + 70), small_style)
            .draw(&mut display)
            .expect("Interface label failed");

        Text::new("Flash: 16MB", Point::new(20, panel_y + 90), small_style)
            .draw(&mut display)
            .expect("Flash label failed");

        let anim_step = frame % 60;
        let dot_x = cx + ((anim_step as i32 * 6 - 180) * 100 / 314) as usize;

        Circle::new(Point::new(dot_x as i32, 290), 8)
            .into_styled(circle_style)
            .draw(&mut display)
            .expect("Dot draw failed");

        Text::with_alignment(
            "Alive",
            Point::new(cx as i32, 315),
            small_style,
            Alignment::Center,
        )
        .draw(&mut display)
        .expect("Alive text failed");
    }
}

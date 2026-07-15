//! T-Display S3 hardware I8080 DMA display test with border demo.
//!
//! Uses the ESP32-S3 LCD_CAM hardware I8080 peripheral.
//! ST7789 init sequence matches LilyGo factory firmware.
//! Landscape mode: 320x170 with row_offset=35 (from TFT_eSPI rotation table).

#![no_std]
#![no_main]

use esp_backtrace as _;

esp_bootloader_esp_idf::esp_app_desc!();

use esp_hal::{
    delay::Delay,
    dma::DmaTxBuf,
    dma_tx_buffer,
    gpio::{Level, Output, OutputConfig},
    lcd_cam::{
        lcd::i8080::{Config, I8080},
        LcdCam,
    },
    main,
    time::Rate,
    Blocking,
};
use esp_println::println;

// T-Display S3 in landscape (rotation 1, MADCTL=0x60):
//   - ST7789 physical: 240 cols x 320 rows
//   - With MV (swap_xy): display coords = 320 wide x 170 tall
//   - colstart=0, rowstart=35 (from TFT_eSPI ST7789_Rotation.h, _init_width==170, case 1)
//   - CASET: 0..319 (display width), RASET: 35..204 (display height + offset)
const DISP_W: usize = 320;
const DISP_H: usize = 170;
const ROW_OFFSET: u16 = 35;
const BORDER: usize = 3;

struct Bus<'d> {
    resources: Option<(I8080<'d, Blocking>, DmaTxBuf)>,
}

impl<'d> Bus<'d> {
    fn use_resources<T>(
        &mut self,
        func: impl FnOnce(I8080<'d, Blocking>, DmaTxBuf) -> (T, I8080<'d, Blocking>, DmaTxBuf),
    ) -> T {
        let (i8080, buf) = self.resources.take().unwrap();
        let (result, i8080, buf) = func(i8080, buf);
        self.resources = Some((i8080, buf));
        result
    }

    pub fn send(&mut self, cmd: u8, data: &[u8]) {
        self.use_resources(|i8080, mut buf| {
            buf.as_mut_slice()[..data.len()].copy_from_slice(data);
            buf.set_length(data.len());
            match i8080.send(cmd, 0, buf) {
                Ok(transfer) => transfer.wait(),
                Err((result, i8080, buf)) => (Err(result), i8080, buf),
            }
        })
        .unwrap();
    }
}

fn fill_region(bus: &mut Bus, x_start: u16, y_start: u16, x_end: u16, y_end: u16, color: [u8; 2]) {
    let x_bytes = x_start.to_be_bytes();
    let xe_bytes = x_end.to_be_bytes();
    let y_bytes = y_start.to_be_bytes();
    let ye_bytes = y_end.to_be_bytes();

    bus.send(0x2A, &[x_bytes[0], x_bytes[1], xe_bytes[0], xe_bytes[1]]);
    bus.send(0x2B, &[y_bytes[0], y_bytes[1], ye_bytes[0], ye_bytes[1]]);

    let width = (x_end - x_start + 1) as usize;
    let height = (y_end - y_start + 1) as usize;
    let total_bytes = width * height * 2;

    let (mut i8080, mut dma_tx_buf) = bus.resources.take().unwrap();
    let buf_cap = dma_tx_buf.capacity();

    for chunk in dma_tx_buf.as_mut_slice().chunks_mut(2) {
        chunk.copy_from_slice(&color);
    }
    dma_tx_buf.set_length(buf_cap);

    let (_, mut i8080, mut dma_tx_buf) = i8080.send(0x2Cu8, 0, dma_tx_buf).unwrap().wait();
    let mut bytes_left = total_bytes.saturating_sub(buf_cap);

    while bytes_left > 0 {
        let chunk_size = bytes_left.min(buf_cap);
        dma_tx_buf.set_length(chunk_size);
        for chunk in dma_tx_buf.as_mut_slice()[..chunk_size].chunks_mut(2) {
            chunk.copy_from_slice(&color);
        }
        let (_, i8080_ret, buf_ret) = i8080.send(0x3Cu8, 0, dma_tx_buf).unwrap().wait();
        i8080 = i8080_ret;
        dma_tx_buf = buf_ret;
        bytes_left -= chunk_size;
    }

    dma_tx_buf.set_length(dma_tx_buf.capacity());
    bus.resources = Some((i8080, dma_tx_buf));
}

#[main]
fn main() -> ! {
    println!("=== T-Display S3 Border Demo ===");

    let peripherals = esp_hal::init(esp_hal::Config::default());

    let _lcd_power = Output::new(peripherals.GPIO15, Level::High, OutputConfig::default());
    let _rd = Output::new(peripherals.GPIO9, Level::High, OutputConfig::default());
    let _backlight = Output::new(peripherals.GPIO38, Level::High, OutputConfig::default());
    let mut reset = Output::new(peripherals.GPIO5, Level::Low, OutputConfig::default());

    let dma_tx_buf = dma_tx_buffer!(32000).unwrap();
    let lcd_cam = LcdCam::new(peripherals.LCD_CAM);
    let i8080 = I8080::new(
        lcd_cam.lcd,
        peripherals.DMA_CH0,
        Config::default().with_frequency(Rate::from_mhz(16)),
    )
    .unwrap()
    .with_dc(peripherals.GPIO7)
    .with_wrx(peripherals.GPIO8)
    .with_cs(peripherals.GPIO6)
    .with_data0(peripherals.GPIO39)
    .with_data1(peripherals.GPIO40)
    .with_data2(peripherals.GPIO41)
    .with_data3(peripherals.GPIO42)
    .with_data4(peripherals.GPIO45)
    .with_data5(peripherals.GPIO46)
    .with_data6(peripherals.GPIO47)
    .with_data7(peripherals.GPIO48);

    let delay = Delay::new();
    let mut bus = Bus {
        resources: Some((i8080, dma_tx_buf)),
    };

    // Hardware reset
    reset.set_low();
    delay.delay_micros(20_000);
    reset.set_high();
    delay.delay_micros(150_000);

    // ST7789 init — LilyGo factory sequence
    bus.send(0x11, &[]);
    delay.delay_micros(120_000);
    bus.send(0x3A, &[0x05]);
    bus.send(0xB2, &[0x0B, 0x0B, 0x00, 0x33, 0x33]);
    bus.send(0xB7, &[0x75]);
    bus.send(0xBB, &[0x28]);
    bus.send(0xC0, &[0x2C]);
    bus.send(0xC2, &[0x01]);
    bus.send(0xC3, &[0x1F]);
    bus.send(0xC6, &[0x13]);
    bus.send(0xD0, &[0xA7]);
    bus.send(0xD0, &[0xA4, 0xA1]);
    bus.send(0xD6, &[0xA1]);
    bus.send(
        0xE0,
        &[
            0xF0, 0x05, 0x0A, 0x06, 0x06, 0x03, 0x2B, 0x32, 0x43, 0x36, 0x11, 0x10, 0x2B, 0x32,
        ],
    );
    bus.send(
        0xE1,
        &[
            0xF0, 0x08, 0x0C, 0x0B, 0x09, 0x24, 0x2B, 0x22, 0x43, 0x38, 0x15, 0x16, 0x2F, 0x37,
        ],
    );
    bus.send(0x21, &[]); // Inversion ON
    bus.send(0x13, &[]); // Normal mode
    bus.send(0x36, &[0x60]); // Landscape: MV + MY
    bus.send(0x29, &[]); // Display ON
    delay.delay_micros(120_000);

    println!("[OK] ST7789 initialized. Drawing border demo...");

    // RGB565 colors (big-endian byte order for I8080 DMA)
    let black: [u8; 2] = [0x00, 0x00];
    let white: [u8; 2] = [0xFF, 0xFF];
    let red: [u8; 2] = [0x00, 0x1F];
    let green: [u8; 2] = [0xE0, 0x07];
    let blue: [u8; 2] = [0xF8, 0x00];

    // Step 1: Fill entire visible area BLACK first (clear any artifacts)
    // CASET: 0..319, RASET: 35..204
    println!("  Clearing screen...");
    fill_region(
        &mut bus,
        0,
        ROW_OFFSET,
        (DISP_W - 1) as u16,
        ROW_OFFSET + DISP_H as u16 - 1,
        black,
    );

    // White border (3px on all edges)
    println!("  Drawing white border...");
    let x_max = (DISP_W - 1) as u16;
    let y_off = ROW_OFFSET;
    let y_max = ROW_OFFSET + (DISP_H - 1) as u16;
    let b = BORDER as u16;

    fill_region(&mut bus, 0, y_off, x_max, y_off + b - 1, white);
    fill_region(&mut bus, 0, y_max - b + 1, x_max, y_max, white);
    fill_region(&mut bus, 0, y_off, b - 1, y_max, white);
    fill_region(&mut bus, x_max - b + 1, y_off, x_max, y_max, white);

    // RGB color bars inside the border
    println!("  Drawing color bars...");
    let inner_x = b;
    let inner_y = y_off + b;
    let inner_w = (DISP_W - 2 * BORDER) as u16;
    let inner_h = (DISP_H - 2 * BORDER) as u16;
    let third = inner_w / 3;

    fill_region(
        &mut bus,
        inner_x,
        inner_y,
        inner_x + third - 1,
        inner_y + inner_h - 1,
        red,
    );
    fill_region(
        &mut bus,
        inner_x + third,
        inner_y,
        inner_x + 2 * third - 1,
        inner_y + inner_h - 1,
        green,
    );
    fill_region(
        &mut bus,
        inner_x + 2 * third,
        inner_y,
        inner_x + inner_w - 1,
        inner_y + inner_h - 1,
        blue,
    );

    println!("=========================================");
    println!("DONE! White border + RGB color bars");
    println!("=========================================");

    loop {
        delay.delay_millis(5_000);
    }
}

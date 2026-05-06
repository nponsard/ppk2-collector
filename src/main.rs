use std::{
    env::args,
    fs::File,
    io::Write,
    sync::mpsc::RecvTimeoutError,
    time::{self, Duration, Instant},
};

use anyhow::Result;
use chrono::{DateTime, Local};
use log::{debug, error, info};
use ppk2::{
    Ppk2,
    measurement::MeasurementMatch::{Match, NoMatch},
    try_find_ppk2_port,
    types::SourceVoltage,
};

const COLLECTION_DURATION_MIN: u64 = 15;

fn main() -> Result<()> {
    let mut args = args();
    args.next();
    let exp_name = args
        .next()
        .map(|s| format!("{}_", s))
        .unwrap_or("".to_string());

    // year-month-day_hour:minute
    let date = Local::now().format("%F_%R");

    let file_name = format!("{}{}.csv", exp_name, date);

    env_logger::init();

    let mut file = File::create(file_name)?;

    let port = try_find_ppk2_port()?;
    let mut ppk2 = Ppk2::new(port, ppk2::types::MeasurementMode::Ampere)?;
    ppk2.set_source_voltage(SourceVoltage::from_millivolts(3500))?;
    ppk2.set_device_power(ppk2::types::DevicePower::Enabled)?;

    let (rx, kill) = ppk2.start_measurement(1)?;

    // Receive measurements
    let mut count = 0u32;
    let mut total: f64 = 0f64;
    let start = Instant::now();
    let r: Result<()> = loop {
        let since_start = Instant::now().duration_since(start);
        // stop after 15 minutes
        if since_start >= Duration::from_mins(COLLECTION_DURATION_MIN) {
            break Ok(());
        }
        let rcv_res = rx.recv_timeout(Duration::from_millis(2000));
        count += 1;
        match rcv_res {
            Ok(Match(m)) => {
                let value = m.micro_amps as f64;
                total += value;
                info!("Last chunk average: {:.3} μA", value);
                // hardcoded CSV formatting, columns :
                // - milliseconds since start
                // - floating point value in micro Amps
                writeln!(file, "{},{:.3}", since_start.as_millis(), value)?;
            }
            Ok(NoMatch) => {
                debug!("No match in the last chunk of measurements");
            }
            Err(RecvTimeoutError::Disconnected) => break Ok(()),
            Err(e) => {
                error!("Error receiving data: {e:?}");
                break Err(e)?;
            }
        }
    };

    let total_duration = Instant::now().duration_since(start);
    let average = total / f64::from(count);

    info!(
        "Average over {} samples in {} seconts: {:.3}μA",
        count,
        total_duration.as_secs(),
        average
    );

    kill()?;

    r?;
    Ok(())
}

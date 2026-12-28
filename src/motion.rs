use crate::{
    frame::CanFrame,
    provenance::{Event, Source},
};
fn axes(values: [f32; 3]) -> [u8; 6] {
    let mut bytes = [0; 6];
    for (pair, v) in bytes.as_chunks_mut::<2>().0.iter_mut().zip(values) {
        *pair = (v.round() as i16).to_le_bytes();
    }
    bytes
}

pub(crate) fn frames(mut emit: impl FnMut(CanFrame, bool)) -> Result<(), String> {
    // Twelve seconds at 50 Hz. The last sample has 10° pitch and 20° roll.
    // Keep the interface empty. The first real connection clears this preview.
    for i in 0..=600 {
        let t = (i as f32 - 600.) * 0.02;
        let pitch = 10. + 18. * (t * 1.2).sin();
        let roll = 20. * (t * 1.6).cos();
        let gyro = axes([
            650. * (t * 2.).sin(),
            480. * (t * 2.6).cos(),
            320. * (t * 4.).cos(),
        ]);
        let accel = axes([
            1250. * (t * 4.).cos(),
            1840. * (t * 3.).sin(),
            7400. + 850. * (t * 6.).sin(),
        ]);
        let mut tilt = [0; 8];
        tilt[..4].copy_from_slice(&pitch.to_le_bytes());
        tilt[4..].copy_from_slice(&roll.to_le_bytes());
        for (id, bytes) in [
            (0x80102, gyro.as_slice()),
            (0x80202, &accel),
            (0x80302, &tilt),
        ] {
            let mut frame = CanFrame::new_eff(id, bytes)?;
            frame.set_timestamp(Some(i * 20_000));
            frame.meta.event = Event::Rx;
            frame.meta.source = Source::App;
            emit(frame, i == 600);
        }
    }
    Ok(())
}

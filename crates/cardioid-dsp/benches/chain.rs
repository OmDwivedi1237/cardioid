//! Cost of one 10 ms block. Real time allows 10 ms for it.

use std::hint::black_box;

use cardioid_dsp::{
    Band, BandKind, Chain, ChainParams, CompressorParams, EqParams, GainParams, GateParams,
    HighPassParams, MAX_BANDS, Processor, Slope,
};
use criterion::{Criterion, criterion_group, criterion_main};

fn everything_on() -> ChainParams {
    let band = Band {
        kind: BandKind::Bell,
        frequency_hz: 1000.0,
        gain_db: 3.0,
        q: 1.0,
    };
    ChainParams {
        bypass: false,
        trim: GainParams {
            enabled: true,
            gain_db: 12.0,
        },
        high_pass: HighPassParams {
            enabled: true,
            slope: Slope::Db24,
            ..Default::default()
        },
        gate: GateParams {
            enabled: true,
            ..Default::default()
        },
        eq: EqParams {
            enabled: true,
            bands: vec![band; MAX_BANDS],
        },
        compressor: CompressorParams {
            enabled: true,
            ..Default::default()
        },
        output: GainParams {
            enabled: true,
            gain_db: 3.0,
        },
    }
}

fn benchmark(criterion: &mut Criterion) {
    let tone: Vec<f32> = (0..480).map(|n| 0.3 * (n as f32 * 0.131).sin()).collect();
    let silence = vec![0.0; 480];
    // Silence would reveal slow subnormal arithmetic. Constant changes keep the filters fading,
    // which is the most work a block can take.
    for (name, input, changing) in [
        ("tone", &tone, false),
        ("silence", &silence, false),
        ("changing settings", &tone, true),
    ] {
        let mut params = everything_on();
        let (mut chain, mut handle) = Chain::new(48_000.0, params.clone()).unwrap();
        for _ in 0..100 {
            chain.process(&mut tone.clone());
        }
        let mut block = input.clone();
        criterion.bench_function(name, |bencher| {
            bencher.iter(|| {
                if changing {
                    params.eq.bands[0].gain_db *= -1.0;
                    params.high_pass.frequency_hz = 260.0 - params.high_pass.frequency_hz;
                    handle.set_params(params.clone()).unwrap();
                }
                block.copy_from_slice(input);
                chain.process(black_box(&mut block));
            });
        });
    }
}

criterion_group!(benches, benchmark);
criterion_main!(benches);

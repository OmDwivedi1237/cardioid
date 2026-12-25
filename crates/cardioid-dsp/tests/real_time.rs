//! Proves that the audio thread never touches the heap. The allocator aborts the test if it does.

use assert_no_alloc::{AllocDisabler, assert_no_alloc};
use cardioid_dsp::{
    Band, BandKind, Chain, ChainParams, EqParams, HighPassParams, MAX_BANDS, Processor, Slope,
};

#[global_allocator]
static ALLOCATOR: AllocDisabler = AllocDisabler;

#[test]
fn processing_does_not_allocate() {
    let (mut chain, mut handle) = Chain::new(48_000.0, ChainParams::default()).unwrap();
    let mut block = [0.5; 480];
    for i in 0..100 {
        // New settings bring a new list of bands, and replace an old one.
        let band = Band {
            kind: BandKind::Bell,
            frequency_hz: 100.0 + i as f32,
            gain_db: 6.0,
            q: 1.0,
        };
        let params = ChainParams {
            high_pass: HighPassParams {
                enabled: true,
                frequency_hz: 60.0 + i as f32,
                slope: [Slope::Db12, Slope::Db24][i % 2],
            },
            eq: EqParams {
                enabled: true,
                bands: vec![band; i % MAX_BANDS + 1],
            },
            ..Default::default()
        };
        handle.set_params(params).unwrap();
        assert_no_alloc(|| chain.process(&mut block));
    }
    assert_no_alloc(|| chain.reset());
}

//! How much context a loaded model can hold in GPU memory (#1355).
//!
//! The model's window (40,960 tokens for every Qwen3) is not what limits a
//! local pass on Apple Silicon. Candle 0.11's quantized Qwen3 runs attention on
//! Metal by copying the whole key/value cache out to every query head and
//! rebuilding it on each step, and it queues all the layers before any of their
//! buffers are freed. So every token of context costs about
//! `layers × 2 × (query heads + key/value heads) × head_dim × 4` bytes of GPU
//! memory at once, on top of the weights: about 1.5 MB a token on Qwen3 8B, and
//! 2 MB on 14B. On a 24 GB M5 that holds 8B to roughly 8,200 tokens of prompt,
//! reasoning, and answer together, and 14B to about 4,100; past it Metal
//! refuses the allocation.
//!
//! [`context_ceiling`] turns that into a token count, so a reasoning pass never
//! thinks its way into running out of memory. On the CPU candle uses flash
//! attention with a preallocated cache, and the window is the limit.

use candle_core::quantized::gguf_file::Content;

/// The shape of a loaded Qwen3 that sets its per-token memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Shape {
    pub layers: u64,
    pub query_heads: u64,
    pub kv_heads: u64,
    pub head_dim: u64,
}

impl Shape {
    /// Read the shape from a GGUF's metadata, or `None` when a key is missing.
    pub(super) fn from_gguf(content: &Content) -> Option<Self> {
        let get = |key: &str| {
            content
                .metadata
                .get(&format!("qwen3.{key}"))
                .and_then(|v| v.to_u32().ok())
                .map(u64::from)
        };
        let query_heads = get("attention.head_count")?;
        let head_dim = get("attention.key_length")
            .or_else(|| get("embedding_length").map(|width| width / query_heads))?;
        Some(Self {
            layers: get("block_count")?,
            query_heads,
            kv_heads: get("attention.head_count_kv")?,
            head_dim,
        })
    }

    /// GPU memory each token of context takes on candle's Metal path: the
    /// key/value cache rebuilt per step plus its copy widened to every query
    /// head, in f32, across all layers.
    pub(super) const fn bytes_per_token(self) -> u64 {
        self.layers * 2 * (self.query_heads + self.kv_heads) * self.head_dim * 4
    }
}

/// The share of Metal's working set a pass may plan on; the rest covers the
/// prefill chunk's attention scores and everything else in flight.
const USABLE_SHARE: f64 = 0.9;

/// How many tokens of context fit: the `window`, or less when `gpu_bytes` (the
/// accelerator's working set, `None` on the CPU) minus the `weights` can't hold
/// that many at [`Shape::bytes_per_token`].
pub(super) fn context_ceiling(
    shape: Option<Shape>,
    weights: u64,
    gpu_bytes: Option<u64>,
    window: u32,
) -> u32 {
    let (Some(shape), Some(gpu_bytes)) = (shape, gpu_bytes) else {
        return window;
    };
    let usable = (gpu_bytes as f64 * USABLE_SHARE) as u64;
    let room = usable.saturating_sub(weights);
    let tokens = room / shape.bytes_per_token().max(1);
    tokens.min(u64::from(window)) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    const QWEN3_8B: Shape = Shape {
        layers: 36,
        query_heads: 32,
        kv_heads: 8,
        head_dim: 128,
    };

    const QWEN3_14B: Shape = Shape {
        layers: 40,
        query_heads: 40,
        kv_heads: 8,
        head_dim: 128,
    };

    const GB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn a_token_of_context_costs_about_a_megabyte_and_a_half_on_8b() {
        assert_eq!(QWEN3_8B.bytes_per_token(), 1_474_560);
        assert_eq!(QWEN3_14B.bytes_per_token(), 1_966_080);
    }

    /// A 24 GB M5 reports a 17.76 GB Metal working set; the Q4_K_M weights are
    /// 4.68 GB (8B) and 8.38 GB (14B).
    const M5_24GB: u64 = 19_069_665_280;

    #[test]
    fn the_ceiling_matches_what_ran_on_a_24_gb_m5() {
        // 8B held 8,100 tokens of context and ran out of memory before 10,000.
        let ceiling = context_ceiling(Some(QWEN3_8B), 5_027_783_488, Some(M5_24GB), 40_960);
        assert!((8_100..10_000).contains(&ceiling), "{ceiling}");
        // 14B has about half the room.
        let ceiling = context_ceiling(Some(QWEN3_14B), 9_001_752_960, Some(M5_24GB), 40_960);
        assert!((3_500..4_500).contains(&ceiling), "{ceiling}");
    }

    #[test]
    fn the_cpu_and_an_unknown_shape_fall_back_to_the_window() {
        assert_eq!(
            context_ceiling(Some(QWEN3_8B), 5 * GB, None, 40_960),
            40_960
        );
        assert_eq!(context_ceiling(None, 5 * GB, Some(18 * GB), 40_960), 40_960);
    }

    #[test]
    fn a_big_machine_is_still_held_to_the_window() {
        let ceiling = context_ceiling(Some(QWEN3_8B), 5 * GB, Some(512 * GB), 40_960);
        assert_eq!(ceiling, 40_960);
    }

    #[test]
    fn weights_bigger_than_the_working_set_leave_no_room() {
        assert_eq!(
            context_ceiling(Some(QWEN3_14B), 20 * GB, Some(18 * GB), 40_960),
            0
        );
    }
}

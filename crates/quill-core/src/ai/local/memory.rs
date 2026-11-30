//! How much context a loaded model can hold in GPU memory (#1355, #1358).
//!
//! The model's window (40,960 tokens for every Qwen3) isn't always what limits a
//! local pass on Apple Silicon. With candle patched for Metal (#1358), each layer
//! keeps an f16 key/value cache that grows in 512-token steps and is read by a
//! fused attention kernel, so a token of context costs `layers × 2 × kv_heads ×
//! head_dim × 2` bytes: about 144 KB on Qwen3 8B and 160 KB on 14B. Growing the
//! cache copies it, so for a moment it takes twice that, and a pass needs a few
//! GB more for its activations on top of the weights.
//!
//! [`context_ceiling`] turns that into a token count, so a reasoning pass never
//! thinks its way into running out of memory, and a prompt that can't fit is
//! refused up front. On a 24 GB M5 it comes to about 30,000 tokens on 8B and
//! 15,000 on 14B. On the CPU candle uses flash attention with a preallocated
//! cache, and the window is the limit.

use candle_core::quantized::gguf_file::Content;

/// The shape of a loaded Qwen3 that sets its per-token memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Shape {
    pub layers: u64,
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
        let head_dim = get("attention.key_length").or_else(|| {
            let width = get("embedding_length")?;
            let heads = get("attention.head_count")?;
            Some(width / heads)
        })?;
        Some(Self {
            layers: get("block_count")?,
            kv_heads: get("attention.head_count_kv")?,
            head_dim,
        })
    }

    /// GPU memory each token of context can take: the f16 key/value cache
    /// across all layers, doubled for the copy made when the cache grows.
    pub(super) const fn bytes_per_token(self) -> u64 {
        const F16: u64 = 2;
        const GROWTH_COPY: u64 = 2;
        self.layers * 2 * self.kv_heads * self.head_dim * F16 * GROWTH_COPY
    }
}

/// The share of Metal's working set a pass may plan on.
const USABLE_SHARE: f64 = 0.9;

/// What a pass needs beyond the weights and the cache: activations, the
/// prompt chunk's attention, the logits, and the allocator's slack. Fitted so
/// the ceiling sits below the one out-of-memory point measured on the patched
/// path (14B, #1358).
const OVERHEAD_BYTES: u64 = 3 * 1024 * 1024 * 1024;

/// How many tokens of context fit: the `window`, or less when `gpu_bytes` (the
/// accelerator's working set, `None` on the CPU) minus the `weights` and
/// [`OVERHEAD_BYTES`] can't hold that many at [`Shape::bytes_per_token`].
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
    let room = usable
        .saturating_sub(weights)
        .saturating_sub(OVERHEAD_BYTES);
    let tokens = room / shape.bytes_per_token().max(1);
    tokens.min(u64::from(window)) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    const QWEN3_8B: Shape = Shape {
        layers: 36,
        kv_heads: 8,
        head_dim: 128,
    };

    const QWEN3_14B: Shape = Shape {
        layers: 40,
        kv_heads: 8,
        head_dim: 128,
    };

    const GB: u64 = 1024 * 1024 * 1024;

    /// A 24 GB M5 reports a 17.76 GB Metal working set; the Q4_K_M weights are
    /// 4.68 GB (8B) and 8.38 GB (14B).
    const M5_24GB: u64 = 19_069_665_280;
    const WEIGHTS_8B: u64 = 5_027_783_488;
    const WEIGHTS_14B: u64 = 9_001_752_960;

    #[test]
    fn a_token_of_context_costs_the_f16_cache_twice_over() {
        assert_eq!(QWEN3_8B.bytes_per_token(), 294_912);
        assert_eq!(QWEN3_14B.bytes_per_token(), 327_680);
    }

    #[test]
    fn the_ceiling_matches_what_ran_on_a_24_gb_m5() {
        // 8B ran 18,100 tokens of context without running out of memory.
        let ceiling = context_ceiling(Some(QWEN3_8B), WEIGHTS_8B, Some(M5_24GB), 40_960);
        assert!(ceiling >= 18_100, "{ceiling}");
        // 14B with an f32 cache ran out near 8,150 tokens, which is about
        // 16,300 at f16; the ceiling stays under it.
        let ceiling = context_ceiling(Some(QWEN3_14B), WEIGHTS_14B, Some(M5_24GB), 40_960);
        assert!((7_100..16_300).contains(&ceiling), "{ceiling}");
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

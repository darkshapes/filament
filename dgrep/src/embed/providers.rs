//! Feature-gated ONNX Runtime execution provider selection.
//!
//! Accelerator EPs are attempted in order; ort falls back to CPU silently
//! when an EP fails to register. CPU is never pushed explicitly.

use ort::ep::ExecutionProviderDispatch;

/// Names of the EPs whose Cargo feature is enabled in this build, in
/// registration order (static info; registration success is decided at load).
#[cfg(any(feature = "coreml", feature = "cuda", feature = "rocm"))]
pub fn provider_names() -> Vec<&'static str> {
    let mut names = Vec::new();
    #[cfg(feature = "coreml")]
    names.push("CoreML");
    #[cfg(feature = "cuda")]
    names.push("CUDA");
    #[cfg(feature = "rocm")]
    names.push("ROCm");
    names
}

/// Unconfigured build: no accelerator EPs compiled in.
#[cfg(not(any(feature = "coreml", feature = "cuda", feature = "rocm")))]
pub fn provider_names() -> Vec<&'static str> {
    Vec::new()
}

/// EPs whose Cargo feature is enabled in this build, in registration order.
#[cfg(any(feature = "coreml", feature = "cuda", feature = "rocm"))]
pub fn execution_providers() -> Vec<ExecutionProviderDispatch> {
    vec![
        #[cfg(feature = "coreml")]
        ort::ep::CoreML::default().build(),
        #[cfg(feature = "cuda")]
        ort::ep::CUDA::default().build(),
        #[cfg(feature = "rocm")]
        ort::ep::ROCm::default().build(),
    ]
}

/// Unconfigured build: ort falls back to CPU on its own.
#[cfg(not(any(feature = "coreml", feature = "cuda", feature = "rocm")))]
pub fn execution_providers() -> Vec<ExecutionProviderDispatch> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unconfigured_build_has_no_providers() {
        #[cfg(not(any(feature = "coreml", feature = "cuda", feature = "rocm")))]
        assert!(execution_providers().is_empty());
    }

    #[test]
    fn providers_do_not_exceed_configured_count() {
        #[allow(unused_mut)] // mut needed only when an accelerator feature is enabled
        let mut max = 0;
        #[cfg(feature = "coreml")]
        {
            max += 1;
        }
        #[cfg(feature = "cuda")]
        {
            max += 1;
        }
        #[cfg(feature = "rocm")]
        {
            max += 1;
        }
        assert!(execution_providers().len() <= max);
    }

    #[test]
    fn names_match_provider_count() {
        assert_eq!(provider_names().len(), execution_providers().len());
    }
}

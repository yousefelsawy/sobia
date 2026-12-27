use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HdrDisplayInfo {
    pub peak_nits: Option<u32>,
    pub max_full_frame_nits: Option<u32>,
    pub display_name: String,
    pub hdr_active: bool,
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn peak_from_luminance(max_nits: f32) -> Option<u32> {
    if !max_nits.is_finite() || max_nits < 100.0 {
        return None;
    }
    Some(max_nits.round().clamp(100.0, 10_000.0) as u32)
}

#[cfg(windows)]
pub fn primary_hdr_peak() -> Result<HdrDisplayInfo, String> {
    use windows::Win32::Graphics::Dxgi::Common::DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020;
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, IDXGIOutput6};
    use windows::core::Interface;

    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }
        .map_err(|error| format!("Windows could not open the display adapter list: {error}"))?;
    let mut adapter_index = 0;
    loop {
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(adapter_index) }) else {
            break;
        };
        adapter_index += 1;
        let mut output_index = 0;
        loop {
            let Ok(output) = (unsafe { adapter.EnumOutputs(output_index) }) else {
                break;
            };
            output_index += 1;
            let Ok(output6) = output.cast::<IDXGIOutput6>() else {
                continue;
            };
            let Ok(desc) = (unsafe { output6.GetDesc1() }) else {
                continue;
            };
            if !desc.AttachedToDesktop.as_bool() {
                continue;
            }
            // Windows places the primary display at desktop origin (0, 0).
            // Cloned outputs can share that origin, so take the first match.
            if desc.DesktopCoordinates.left != 0 || desc.DesktopCoordinates.top != 0 {
                continue;
            }
            let end = desc
                .DeviceName
                .iter()
                .position(|&unit| unit == 0)
                .unwrap_or(desc.DeviceName.len());
            let display_name = String::from_utf16_lossy(&desc.DeviceName[..end]);
            // DXGI's MaxLuminance is useful as a peak only while Windows HDR
            // is active. With HDR off it describes the SDR desktop, not the
            // panel's HDR capability, so it must not be mistaken for a peak.
            let hdr_active = desc.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020;
            let peak_nits = if hdr_active {
                peak_from_luminance(desc.MaxLuminance)
            } else {
                None
            };
            let max_full_frame_nits = if hdr_active {
                peak_from_luminance(desc.MaxFullFrameLuminance)
            } else {
                None
            };
            return Ok(HdrDisplayInfo {
                peak_nits,
                max_full_frame_nits,
                display_name,
                hdr_active,
            });
        }
    }
    Err("Windows did not identify an active primary display.".into())
}

#[cfg(not(windows))]
pub fn primary_hdr_peak() -> Result<HdrDisplayInfo, String> {
    Err("Automatic HDR display detection is only available on Windows.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peak_luminance_is_rounded_and_bounded_or_rejected() {
        assert_eq!(peak_from_luminance(f32::NAN), None);
        assert_eq!(peak_from_luminance(0.0), None);
        assert_eq!(peak_from_luminance(99.9), None);
        assert_eq!(peak_from_luminance(100.0), Some(100));
        assert_eq!(peak_from_luminance(1532.6), Some(1533));
        assert_eq!(peak_from_luminance(20_000.0), Some(10_000));
    }

    #[test]
    fn primary_display_probe_only_reports_a_peak_while_hdr_is_active() {
        match primary_hdr_peak() {
            Ok(info) => {
                assert_ne!(info.display_name, "");
                if info.hdr_active {
                    assert!(
                        info.peak_nits
                            .is_some_and(|peak| (100..=10_000).contains(&peak))
                    );
                } else {
                    assert!(info.peak_nits.is_none());
                    assert!(info.max_full_frame_nits.is_none());
                }
            }
            Err(message) => assert_ne!(message, ""),
        }
    }
}

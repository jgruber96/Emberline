//! A very small HEVC encoder, for making HEIC test inputs.
//!
//! Every picture is coded as PCM: the samples are stored as they are, in
//! the bitstream, and nothing is predicted or transformed. That is a part of
//! the standard every decoder implements, so the files are real HEVC that
//! any HEIC reader opens. It keeps the encoder to what the syntax requires
//! around the samples: the parameter sets, a slice header, and three
//! arithmetic-coded bins in each 32 x 32 coding unit. The files are larger
//! than a camera's, and exactly reproducible.
//!
//! Written from ITU-T H.265 (V10, 07/2024): clause 7.3 for the syntax and
//! clause 9.3 for CABAC. H.265 describes only the arithmetic decoder; the
//! encoder that matches it is the one H.264 gives in its clause 9.3.4, which
//! is followed here.
//!
//! Decoding is not here. `ember-import`'s tests read these files back, and
//! Windows' own HEIF decoder opens them too (`PLAN.md` says how that was
//! checked).

use ember_core::error::{Error, Result};

/// The size of a coding tree block, and of every coding unit, in luma
/// samples. With the two equal, the coding tree has no split flags to code.
pub(crate) const BLOCK: u32 = 32;

/// The slice's quantisation parameter. Nothing is quantised; it sets the
/// starting state of the one context variable used (clause 9.3.2.2).
const SLICE_QP: i32 = 26;

/// NAL unit types (H.265 Table 7-1).
const VPS_NUT: u8 = 32;
const SPS_NUT: u8 = 33;
const PPS_NUT: u8 = 34;
const IDR_W_RADL: u8 = 19;

/// The `initValue` of `part_mode`'s first bin in an I slice (Table 9-11).
const PART_MODE_INIT: u8 = 184;

/// A picture as the encoder takes it: a luma plane and two chroma planes at
/// half the size each way (4:2:0), each sample `bit_depth` bits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Planes {
    /// The coded width and height: multiples of [`BLOCK`].
    pub width: u32,
    /// See `width`.
    pub height: u32,
    /// 8 or 10.
    pub bit_depth: u8,
    /// `width * height` luma samples, row by row.
    pub y: Vec<u16>,
    /// `width / 2 * height / 2` samples of Cb, row by row.
    pub cb: Vec<u16>,
    /// The same for Cr.
    pub cr: Vec<u16>,
    /// The colour description to state in the stream's video usability
    /// information, as cameras do, or none.
    pub signal: Option<Signal>,
}

/// How the samples are to be turned back into colour, as ITU-T H.273 codes
/// it: what the HEIF file's `nclx` box also says. Some readers take it from
/// the stream (Windows' does, for the range of an 8-bit picture), so a file
/// that states one states the other, the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Signal {
    /// `ColourPrimaries`.
    pub primaries: u8,
    /// `TransferCharacteristics`.
    pub transfer: u8,
    /// `MatrixCoefficients`.
    pub matrix: u8,
    /// `VideoFullRangeFlag`.
    pub full_range: bool,
}

/// A coded picture: the parameter sets, which go in the HEIF file's `hvcC`
/// property, and the slice, which is the item's data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Coded {
    /// The video parameter set, as a NAL unit without a length.
    pub vps: Vec<u8>,
    /// The sequence parameter set.
    pub sps: Vec<u8>,
    /// The picture parameter set.
    pub pps: Vec<u8>,
    /// The one slice of the picture.
    pub slice: Vec<u8>,
    /// What `profile_tier_level` said, for the `hvcC` record.
    pub profile: Profile,
}

/// The general profile, tier and level, as both the SPS and `hvcC` state
/// them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Profile {
    /// 1 for Main, 2 for Main 10.
    pub idc: u8,
    /// `general_profile_compatibility_flag[0..32]`, flag 0 the high bit.
    pub compatibility: u32,
    /// `general_level_idc`: thirty times the level.
    pub level: u8,
}

impl Profile {
    /// The 48 bits of `general_constraint_indicator_flags`, high bit first:
    /// progressive frames only, and nothing else claimed.
    pub(crate) const CONSTRAINTS: [u8; 6] = [0b1001_0000, 0, 0, 0, 0, 0];

    fn for_picture(bit_depth: u8, width: u32, height: u32) -> Self {
        // Main accepts what Main 10 accepts, so a Main picture claims both.
        let (idc, compatibility) = if bit_depth == 8 {
            (1, (1 << 30) | (1 << 29))
        } else {
            (2, 1 << 29)
        };
        // The lowest level whose MaxLumaPs holds the picture (Table A.8).
        // The pictures made here are small; level 6.2 holds any of them.
        let samples = u64::from(width) * u64::from(height);
        let level = [
            (36_864, 30),
            (122_880, 60),
            (245_760, 63),
            (552_960, 90),
            (983_040, 93),
            (2_228_224, 120),
            (8_912_896, 150),
        ]
        .into_iter()
        .find(|&(most, _)| samples <= most)
        .map_or(186, |(_, level)| level);
        Profile {
            idc,
            compatibility,
            level,
        }
    }
}

/// Codes `planes` as one IDR picture, of which the top-left `width` x
/// `height` are shown (the conformance window crops the rest). `width` and
/// `height` must be even: 4:2:0 crops in steps of two.
pub(crate) fn encode(planes: &Planes, width: u32, height: u32) -> Result<Coded> {
    let Planes {
        width: coded_width,
        height: coded_height,
        bit_depth,
        ..
    } = *planes;
    if coded_width == 0
        || coded_height == 0
        || coded_width % BLOCK != 0
        || coded_height % BLOCK != 0
        || width > coded_width
        || height > coded_height
        || width == 0
        || height == 0
        || !width.is_multiple_of(2)
        || !height.is_multiple_of(2)
        || coded_width - width >= BLOCK
        || coded_height - height >= BLOCK
        || !matches!(bit_depth, 8 | 10)
    {
        return Err(Error::invalid(
            "HEVC picture",
            "",
            format!(
                "{coded_width} x {coded_height} at {bit_depth} bits, showing {width} x {height}, \
                 is not a picture this encoder codes"
            ),
        ));
    }
    let samples = (coded_width * coded_height) as usize;
    if planes.y.len() != samples || planes.cb.len() != samples / 4 || planes.cr.len() != samples / 4
    {
        return Err(Error::invalid(
            "HEVC picture",
            "",
            "the planes are not the size the picture says",
        ));
    }
    let profile = Profile::for_picture(bit_depth, coded_width, coded_height);
    Ok(Coded {
        vps: nal(VPS_NUT, &vps(profile)),
        sps: nal(SPS_NUT, &sps(planes, width, height, profile)),
        pps: nal(PPS_NUT, &pps()),
        slice: nal(IDR_W_RADL, &slice(planes)?),
        profile,
    })
}

/// Wraps a raw byte sequence payload in a NAL unit: the two-byte header
/// (layer 0, temporal layer 0), and an emulation prevention byte wherever
/// the payload would otherwise contain a start code (clause 7.4.2).
fn nal(unit_type: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + payload.len() / 64 + 2);
    out.extend_from_slice(&[unit_type << 1, 1]);
    let mut zeros = 0;
    for &byte in payload {
        if zeros >= 2 && byte <= 3 {
            out.push(3);
            zeros = 0;
        }
        out.push(byte);
        zeros = if byte == 0 { zeros + 1 } else { 0 };
    }
    out
}

/// Bits, most significant first.
#[derive(Debug, Default)]
struct Bits {
    bytes: Vec<u8>,
    /// How many bits of the last byte are used, 0 to 7; 0 when it is full
    /// or there is none.
    used: u32,
}

impl Bits {
    fn bit(&mut self, bit: bool) {
        if self.used == 0 {
            self.bytes.push(0);
        }
        if bit && let Some(last) = self.bytes.last_mut() {
            *last |= 0x80 >> self.used;
        }
        self.used = (self.used + 1) % 8;
    }

    /// The low `count` bits of `value`.
    fn put(&mut self, value: u32, count: u32) {
        for shift in (0..count).rev() {
            self.bit((value >> shift) & 1 == 1);
        }
    }

    fn flag(&mut self, flag: bool) {
        self.bit(flag);
    }

    /// `ue(v)`: unsigned Exp-Golomb (clause 9.2).
    fn ue(&mut self, value: u32) {
        let coded = u64::from(value) + 1;
        let length = 64 - coded.leading_zeros();
        self.put(0, length - 1);
        for shift in (0..length).rev() {
            self.bit((coded >> shift) & 1 == 1);
        }
    }

    /// `se(v)`: signed Exp-Golomb.
    fn se(&mut self, value: i32) {
        let mapped = if value > 0 {
            2 * value.unsigned_abs() - 1
        } else {
            2 * value.unsigned_abs()
        };
        self.ue(mapped);
    }

    /// Zeros to the end of the byte.
    fn align_with_zeros(&mut self) {
        while self.used != 0 {
            self.bit(false);
        }
    }

    /// `rbsp_trailing_bits()`: a one, then zeros to the end of the byte.
    fn trailing(&mut self) {
        self.bit(true);
        self.align_with_zeros();
    }
}

/// `profile_tier_level(1, 0)` (clause 7.3.3).
fn profile_tier_level(bits: &mut Bits, profile: Profile) {
    bits.put(0, 2); // general_profile_space
    bits.flag(false); // general_tier_flag: Main tier
    bits.put(u32::from(profile.idc), 5);
    bits.put(profile.compatibility, 32);
    for byte in Profile::CONSTRAINTS {
        bits.put(u32::from(byte), 8);
    }
    bits.put(u32::from(profile.level), 8);
}

/// `video_parameter_set_rbsp()` (clause 7.3.2.1).
fn vps(profile: Profile) -> Vec<u8> {
    let mut bits = Bits::default();
    bits.put(0, 4); // vps_video_parameter_set_id
    bits.flag(true); // vps_base_layer_internal_flag
    bits.flag(true); // vps_base_layer_available_flag
    bits.put(0, 6); // vps_max_layers_minus1
    bits.put(0, 3); // vps_max_sub_layers_minus1
    bits.flag(true); // vps_temporal_id_nesting_flag
    bits.put(0xFFFF, 16); // vps_reserved_0xffff_16bits
    profile_tier_level(&mut bits, profile);
    bits.flag(true); // vps_sub_layer_ordering_info_present_flag
    bits.ue(0); // vps_max_dec_pic_buffering_minus1
    bits.ue(0); // vps_max_num_reorder_pics
    bits.ue(0); // vps_max_latency_increase_plus1
    bits.put(0, 6); // vps_max_layer_id
    bits.ue(0); // vps_num_layer_sets_minus1
    bits.flag(false); // vps_timing_info_present_flag
    bits.flag(false); // vps_extension_flag
    bits.trailing();
    bits.bytes
}

/// `seq_parameter_set_rbsp()` (clause 7.3.2.2): 4:2:0, coding units of
/// [`BLOCK`] and no smaller, PCM allowed at that size and the loop filters
/// kept off it.
fn sps(planes: &Planes, width: u32, height: u32, profile: Profile) -> Vec<u8> {
    let depth = u32::from(planes.bit_depth);
    let mut bits = Bits::default();
    bits.put(0, 4); // sps_video_parameter_set_id
    bits.put(0, 3); // sps_max_sub_layers_minus1
    bits.flag(true); // sps_temporal_id_nesting_flag
    profile_tier_level(&mut bits, profile);
    bits.ue(0); // sps_seq_parameter_set_id
    bits.ue(1); // chroma_format_idc: 4:2:0
    bits.ue(planes.width); // pic_width_in_luma_samples
    bits.ue(planes.height); // pic_height_in_luma_samples
    let cropped = width < planes.width || height < planes.height;
    bits.flag(cropped); // conformance_window_flag
    if cropped {
        // In chroma samples: two luma samples each way.
        bits.ue(0); // conf_win_left_offset
        bits.ue((planes.width - width) / 2); // conf_win_right_offset
        bits.ue(0); // conf_win_top_offset
        bits.ue((planes.height - height) / 2); // conf_win_bottom_offset
    }
    bits.ue(depth - 8); // bit_depth_luma_minus8
    bits.ue(depth - 8); // bit_depth_chroma_minus8
    bits.ue(0); // log2_max_pic_order_cnt_lsb_minus4
    bits.flag(true); // sps_sub_layer_ordering_info_present_flag
    bits.ue(0); // sps_max_dec_pic_buffering_minus1
    bits.ue(0); // sps_max_num_reorder_pics
    bits.ue(0); // sps_max_latency_increase_plus1
    bits.ue(BLOCK.trailing_zeros() - 3); // log2_min_luma_coding_block_size_minus3
    bits.ue(0); // log2_diff_max_min_luma_coding_block_size
    bits.ue(0); // log2_min_luma_transform_block_size_minus2: 4
    bits.ue(3); // log2_diff_max_min_luma_transform_block_size: 32
    bits.ue(0); // max_transform_hierarchy_depth_inter
    bits.ue(0); // max_transform_hierarchy_depth_intra
    bits.flag(false); // scaling_list_enabled_flag
    bits.flag(false); // amp_enabled_flag
    bits.flag(false); // sample_adaptive_offset_enabled_flag
    bits.flag(true); // pcm_enabled_flag
    bits.put(depth - 1, 4); // pcm_sample_bit_depth_luma_minus1
    bits.put(depth - 1, 4); // pcm_sample_bit_depth_chroma_minus1
    bits.ue(BLOCK.trailing_zeros() - 3); // log2_min_pcm_luma_coding_block_size_minus3
    bits.ue(0); // log2_diff_max_min_pcm_luma_coding_block_size
    bits.flag(true); // pcm_loop_filter_disabled_flag
    bits.ue(0); // num_short_term_ref_pic_sets
    bits.flag(false); // long_term_ref_pics_present_flag
    bits.flag(false); // sps_temporal_mvp_enabled_flag
    bits.flag(false); // strong_intra_smoothing_enabled_flag
    bits.flag(planes.signal.is_some()); // vui_parameters_present_flag
    if let Some(signal) = planes.signal {
        vui(&mut bits, signal);
    }
    bits.flag(false); // sps_extension_present_flag
    bits.trailing();
    bits.bytes
}

/// `vui_parameters()` (clause E.2.1): the colour description, and nothing
/// else.
fn vui(bits: &mut Bits, signal: Signal) {
    bits.flag(false); // aspect_ratio_info_present_flag
    bits.flag(false); // overscan_info_present_flag
    bits.flag(true); // video_signal_type_present_flag
    bits.put(5, 3); // video_format: unspecified
    bits.flag(signal.full_range); // video_full_range_flag
    bits.flag(true); // colour_description_present_flag
    bits.put(u32::from(signal.primaries), 8);
    bits.put(u32::from(signal.transfer), 8);
    bits.put(u32::from(signal.matrix), 8);
    bits.flag(false); // chroma_loc_info_present_flag
    bits.flag(false); // neutral_chroma_indication_flag
    bits.flag(false); // field_seq_flag
    bits.flag(false); // frame_field_info_present_flag
    bits.flag(false); // default_display_window_flag
    bits.flag(false); // vui_timing_info_present_flag
    bits.flag(false); // bitstream_restriction_flag
}

/// `pic_parameter_set_rbsp()` (clause 7.3.2.3), with the deblocking filter
/// off.
fn pps() -> Vec<u8> {
    let mut bits = Bits::default();
    bits.ue(0); // pps_pic_parameter_set_id
    bits.ue(0); // pps_seq_parameter_set_id
    bits.flag(false); // dependent_slice_segments_enabled_flag
    bits.flag(false); // output_flag_present_flag
    bits.put(0, 3); // num_extra_slice_header_bits
    bits.flag(false); // sign_data_hiding_enabled_flag
    bits.flag(false); // cabac_init_present_flag
    bits.ue(0); // num_ref_idx_l0_default_active_minus1
    bits.ue(0); // num_ref_idx_l1_default_active_minus1
    bits.se(SLICE_QP - 26); // init_qp_minus26
    bits.flag(false); // constrained_intra_pred_flag
    bits.flag(false); // transform_skip_enabled_flag
    bits.flag(false); // cu_qp_delta_enabled_flag
    bits.se(0); // pps_cb_qp_offset
    bits.se(0); // pps_cr_qp_offset
    bits.flag(false); // pps_slice_chroma_qp_offsets_present_flag
    bits.flag(false); // weighted_pred_flag
    bits.flag(false); // weighted_bipred_flag
    bits.flag(false); // transquant_bypass_enabled_flag
    bits.flag(false); // tiles_enabled_flag
    bits.flag(false); // entropy_coding_sync_enabled_flag
    bits.flag(false); // pps_loop_filter_across_slices_enabled_flag
    bits.flag(true); // deblocking_filter_control_present_flag
    bits.flag(false); // deblocking_filter_override_enabled_flag
    bits.flag(true); // pps_deblocking_filter_disabled_flag
    bits.flag(false); // pps_scaling_list_data_present_flag
    bits.flag(false); // lists_modification_present_flag
    bits.ue(0); // log2_parallel_merge_level_minus2
    bits.flag(false); // slice_segment_header_extension_present_flag
    bits.flag(false); // pps_extension_present_flag
    bits.trailing();
    bits.bytes
}

/// `slice_segment_layer_rbsp()`: the header of an I slice that is the whole
/// picture, then every coding tree unit as one PCM coding unit.
fn slice(planes: &Planes) -> Result<Vec<u8>> {
    let mut bits = Bits::default();
    // slice_segment_header() (clause 7.3.6.1)
    bits.flag(true); // first_slice_segment_in_pic_flag
    bits.flag(false); // no_output_of_prior_pics_flag
    bits.ue(0); // slice_pic_parameter_set_id
    bits.ue(2); // slice_type: I
    bits.se(0); // slice_qp_delta
    bits.trailing(); // byte_alignment(): a one, then zeros

    // slice_segment_data() (clause 7.3.8.1)
    let mut coder = Arithmetic::new();
    let mut part_mode = Context::new(PART_MODE_INIT, SLICE_QP)?;
    let depth = u32::from(planes.bit_depth);
    let across = planes.width / BLOCK;
    let down = planes.height / BLOCK;
    for row in 0..down {
        for column in 0..across {
            // coding_unit(): part_mode's one bin, 1 for PART_2Nx2N (Table
            // 9-43), then pcm_flag, coded as a terminating bin.
            coder.encode_most_probable(&mut bits, &mut part_mode, true)?;
            coder.terminate(&mut bits, true);
            // pcm_alignment_zero_bit, then pcm_sample() (clause 7.3.8.7).
            bits.align_with_zeros();
            let (x0, y0) = (column * BLOCK, row * BLOCK);
            for y in y0..y0 + BLOCK {
                for x in x0..x0 + BLOCK {
                    bits.put(u32::from(planes.y[(y * planes.width + x) as usize]), depth);
                }
            }
            let chroma_width = planes.width / 2;
            for plane in [&planes.cb, &planes.cr] {
                for y in y0 / 2..(y0 + BLOCK) / 2 {
                    for x in x0 / 2..(x0 + BLOCK) / 2 {
                        bits.put(u32::from(plane[(y * chroma_width + x) as usize]), depth);
                    }
                }
            }
            // The arithmetic coder starts afresh after PCM samples (clause
            // 9.3.2.5); the context variables carry on.
            coder = Arithmetic::new();
            let last = row + 1 == down && column + 1 == across;
            coder.terminate(&mut bits, last); // end_of_slice_segment_flag
        }
    }
    // The last terminating bin's flush wrote the rbsp_stop_one_bit; the
    // alignment zeros follow it.
    bits.align_with_zeros();
    Ok(bits.bytes)
}

/// One context variable: `pStateIdx` and `valMps` (clause 9.3.2.2).
#[derive(Debug, Clone, Copy)]
struct Context {
    state: usize,
    most_probable: bool,
}

impl Context {
    /// The variable's starting state for a slice of quantisation parameter
    /// `qp`, from its `initValue`.
    fn new(init_value: u8, qp: i32) -> Result<Self> {
        let slope = i32::from(init_value >> 4) * 5 - 45;
        let offset = (i32::from(init_value & 15) << 3) - 16;
        let state = (((slope * qp.clamp(0, 51)) >> 4) + offset).clamp(1, 126);
        let most_probable = state > 63;
        let state = if most_probable {
            state - 64
        } else {
            63 - state
        };
        Ok(Context {
            state: usize::try_from(state)
                .map_err(|_| Error::invalid("CABAC context", "", "a negative state"))?,
            most_probable,
        })
    }
}

/// The arithmetic encoder of H.264 clause 9.3.4.2, for the bins H.265's
/// decoder expects.
#[derive(Debug)]
struct Arithmetic {
    low: u32,
    range: u32,
    outstanding: u32,
    first: bool,
}

impl Arithmetic {
    fn new() -> Self {
        Arithmetic {
            low: 0,
            range: 510,
            outstanding: 0,
            first: true,
        }
    }

    /// Codes `bin` with `context`, which must be the value the context
    /// holds more probable: the only kind of bin a PCM picture needs, since
    /// `part_mode` starts out expecting PART_2Nx2N and is never told
    /// otherwise.
    fn encode_most_probable(
        &mut self,
        bits: &mut Bits,
        context: &mut Context,
        bin: bool,
    ) -> Result<()> {
        if bin != context.most_probable {
            return Err(Error::invalid(
                "CABAC bin",
                "",
                "this encoder codes only the more probable value of a context",
            ));
        }
        let quarter = ((self.range >> 6) & 3) as usize;
        self.range -= u32::from(RANGE_TAB_LPS[context.state][quarter]);
        context.state = (context.state + 1).min(62);
        self.renormalize(bits);
        Ok(())
    }

    /// `EncodeTerminate` (H.264 9.3.4.5), with the flush that follows a one.
    fn terminate(&mut self, bits: &mut Bits, bin: bool) {
        self.range -= 2;
        if bin {
            self.low += self.range;
            // EncodeFlush
            self.range = 2;
            self.renormalize(bits);
            self.put_bit(bits, (self.low >> 9) & 1 == 1);
            bits.put(((self.low >> 7) & 3) | 1, 2);
        } else {
            self.renormalize(bits);
        }
    }

    /// `RenormE`.
    fn renormalize(&mut self, bits: &mut Bits) {
        while self.range < 256 {
            if self.low < 256 {
                self.put_bit(bits, false);
            } else if self.low >= 512 {
                self.low -= 512;
                self.put_bit(bits, true);
            } else {
                self.low -= 256;
                self.outstanding += 1;
            }
            self.range <<= 1;
            self.low <<= 1;
        }
    }

    /// `PutBit`.
    fn put_bit(&mut self, bits: &mut Bits, bit: bool) {
        if self.first {
            self.first = false;
        } else {
            bits.bit(bit);
        }
        while self.outstanding > 0 {
            bits.bit(!bit);
            self.outstanding -= 1;
        }
    }
}

/// `rangeTabLPS[pStateIdx][qRangeIdx]` (H.265 Table 9-52, the same as
/// H.264 Table 9-44).
const RANGE_TAB_LPS: [[u8; 4]; 64] = [
    [128, 176, 208, 240],
    [128, 167, 197, 227],
    [128, 158, 187, 216],
    [123, 150, 178, 205],
    [116, 142, 169, 195],
    [111, 135, 160, 185],
    [105, 128, 152, 175],
    [100, 122, 144, 166],
    [95, 116, 137, 158],
    [90, 110, 130, 150],
    [85, 104, 123, 142],
    [81, 99, 117, 135],
    [77, 94, 111, 128],
    [73, 89, 105, 122],
    [69, 85, 100, 116],
    [66, 80, 95, 110],
    [62, 76, 90, 104],
    [59, 72, 86, 99],
    [56, 69, 81, 94],
    [53, 65, 77, 89],
    [51, 62, 73, 85],
    [48, 59, 69, 80],
    [46, 56, 66, 76],
    [43, 53, 63, 72],
    [41, 50, 59, 69],
    [39, 48, 56, 65],
    [37, 45, 54, 62],
    [35, 43, 51, 59],
    [33, 41, 48, 56],
    [32, 39, 46, 53],
    [30, 37, 43, 50],
    [29, 35, 41, 48],
    [27, 33, 39, 45],
    [26, 31, 37, 43],
    [24, 30, 35, 41],
    [23, 28, 33, 39],
    [22, 27, 32, 37],
    [21, 26, 30, 35],
    [20, 24, 29, 33],
    [19, 23, 27, 31],
    [18, 22, 26, 30],
    [17, 21, 25, 28],
    [16, 20, 23, 27],
    [15, 19, 22, 25],
    [14, 18, 21, 24],
    [14, 17, 20, 23],
    [13, 16, 19, 22],
    [12, 15, 18, 21],
    [12, 14, 17, 20],
    [11, 14, 16, 19],
    [11, 13, 15, 18],
    [10, 12, 15, 17],
    [10, 12, 14, 16],
    [9, 11, 13, 15],
    [9, 11, 12, 14],
    [8, 10, 12, 14],
    [8, 9, 11, 13],
    [7, 9, 11, 12],
    [7, 9, 10, 12],
    [7, 8, 10, 11],
    [6, 8, 9, 11],
    [6, 7, 9, 10],
    [6, 7, 8, 9],
    [2, 2, 2, 2],
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exp_golomb_codes_are_the_standards() {
        // Table 9-2: 0 is "1", 1 is "010", 2 is "011", 3 is "00100".
        let mut bits = Bits::default();
        for value in [0, 1, 2, 3] {
            bits.ue(value);
        }
        bits.align_with_zeros();
        assert_eq!(bits.bytes, [0b1010_0110, 0b0100_0000]);
        // Table 9-3: +1 is "010", -1 is "011", +2 is "00100".
        let mut bits = Bits::default();
        for value in [1, -1, 2] {
            bits.se(value);
        }
        bits.align_with_zeros();
        assert_eq!(bits.bytes, [0b0100_1100, 0b1000_0000]);
    }

    #[test]
    fn a_start_code_in_a_payload_is_broken_up() {
        assert_eq!(
            nal(1, &[0, 0, 1, 0, 0, 0, 5, 0, 0]),
            [2, 1, 0, 0, 3, 1, 0, 0, 3, 0, 5, 0, 0]
        );
    }

    #[test]
    fn part_mode_starts_out_expecting_one_partition() {
        // initValue 184 at QP 26: preCtxState 64, so valMps 1, pStateIdx 0.
        let context = Context::new(PART_MODE_INIT, SLICE_QP).unwrap();
        assert!(context.most_probable);
        assert_eq!(context.state, 0);
    }

    #[test]
    fn a_picture_that_cannot_be_coded_is_refused() {
        let planes = |width: u32, height: u32| Planes {
            width,
            height,
            bit_depth: 8,
            y: vec![0; (width * height) as usize],
            cb: vec![0; (width * height / 4) as usize],
            cr: vec![0; (width * height / 4) as usize],
            signal: None,
        };
        assert!(encode(&planes(64, 32), 64, 32).is_ok());
        assert!(encode(&planes(64, 32), 63, 32).is_err(), "odd width");
        assert!(
            encode(&planes(64, 32), 30, 32).is_err(),
            "a whole block cropped"
        );
        assert!(encode(&planes(60, 32), 60, 32).is_err(), "not whole blocks");
    }
}

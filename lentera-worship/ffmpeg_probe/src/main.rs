use ffmpeg_the_third::ffi;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::time::Instant;

fn text(p: *const c_char) -> String {
    if p.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(p).to_string_lossy().into_owned() }
    }
}

fn hap_section(data: &[u8]) -> String {
    if data.len() < 4 {
        return "paket terlalu pendek".to_string();
    }
    let size3 = data[0] as usize | (data[1] as usize) << 8 | (data[2] as usize) << 16;
    let (len, header) = if size3 == 0 && data.len() >= 8 {
        (
            u32::from_le_bytes([data[4], data[5], data[6], data[7]]) as usize,
            8,
        )
    } else {
        (size3, 4)
    };
    let t = data[3];
    let compressor = match t >> 4 {
        0xA => "tanpa kompresi",
        0xB => "Snappy",
        0xC => "complex (chunk)",
        _ => "tidak dikenal",
    };
    let format = match t & 0x0F {
        0x0B => "DXT1 (BC1)",
        0x0E => "DXT5 (BC3)",
        0x0F => "YCoCg DXT5",
        0x01 => "BC4",
        _ => "tidak dikenal",
    };
    format!(
        "tipe bagian 0x{:02X}: kompresor {}, tekstur {}, header {} byte, isi {} byte, paket {} byte",
        t,
        compressor,
        format,
        header,
        len,
        data.len()
    )
}

fn check_license() -> bool {
    let license = text(unsafe { ffi::avutil_license() });
    let config = text(unsafe { ffi::avcodec_configuration() });
    println!("lisensi termuat: {license}");
    println!("konfigurasi: {config}");
    let ok = license.starts_with("LGPL version 2.1")
        && !config.contains("--enable-gpl")
        && !config.contains("--enable-nonfree")
        && !config.contains("--enable-version3");
    if ok {
        println!("pagar lisensi: LOLOS (LGPL 2.1, tanpa gpl/nonfree/version3)");
    } else {
        println!("pagar lisensi: GAGAL (bukan LGPL 2.1 murni, build ini tidak boleh dibundel)");
    }
    ok
}

fn probe(path: &str) -> Result<(), String> {
    unsafe {
        let c_path = CString::new(path).map_err(|e| e.to_string())?;
        let mut ctx: *mut ffi::AVFormatContext = std::ptr::null_mut();
        let r = ffi::avformat_open_input(
            &mut ctx,
            c_path.as_ptr(),
            std::ptr::null(),
            std::ptr::null_mut(),
        );
        if r < 0 {
            return Err(format!("avformat_open_input gagal, kode {r}"));
        }
        let r = ffi::avformat_find_stream_info(ctx, std::ptr::null_mut());
        if r < 0 {
            ffi::avformat_close_input(&mut ctx);
            return Err(format!("avformat_find_stream_info gagal, kode {r}"));
        }
        let video_type = std::mem::transmute::<i32, ffi::AVMediaType>(0);
        let idx = ffi::av_find_best_stream(ctx, video_type, -1, -1, std::ptr::null_mut(), 0);
        if idx < 0 {
            ffi::avformat_close_input(&mut ctx);
            return Err("stream video tidak ditemukan".to_string());
        }
        let stream = *(*ctx).streams.add(idx as usize);
        let par = (*stream).codecpar;
        let codec_name = text(ffi::avcodec_get_name((*par).codec_id));
        let rate = (*stream).avg_frame_rate;
        let fps = if rate.num > 0 && rate.den > 0 {
            rate.num as f64 / rate.den as f64
        } else {
            25.0
        };
        println!(
            "berkas: {} | codec {} | {}x{} | {:.3} fps",
            path,
            codec_name,
            (*par).width,
            (*par).height,
            fps
        );

        let codec = ffi::avcodec_find_decoder((*par).codec_id);
        if codec.is_null() {
            ffi::avformat_close_input(&mut ctx);
            return Err(format!(
                "decoder {codec_name} tidak ada di build FFmpeg ini"
            ));
        }
        let mut dec = ffi::avcodec_alloc_context3(codec);
        ffi::avcodec_parameters_to_context(dec, par);
        (*dec).thread_count = 0;
        let r = ffi::avcodec_open2(dec, codec, std::ptr::null_mut());
        if r < 0 {
            ffi::avcodec_free_context(&mut dec);
            ffi::avformat_close_input(&mut ctx);
            return Err(format!("avcodec_open2 gagal, kode {r}"));
        }

        let mut pkt = ffi::av_packet_alloc();
        let mut frame = ffi::av_frame_alloc();
        let mut frames = 0u32;
        let mut first_packet = true;
        let start = Instant::now();

        while ffi::av_read_frame(ctx, pkt) >= 0 {
            if (*pkt).stream_index == idx {
                if first_packet {
                    first_packet = false;
                    let data = std::slice::from_raw_parts((*pkt).data, (*pkt).size as usize);
                    let head: Vec<String> =
                        data.iter().take(8).map(|b| format!("{:02X}", b)).collect();
                    println!(
                        "paket pertama: {} byte, awal: {}",
                        data.len(),
                        head.join(" ")
                    );
                    if codec_name == "hap" {
                        println!("HAP: {}", hap_section(data));
                    }
                }
                if ffi::avcodec_send_packet(dec, pkt) >= 0 {
                    while ffi::avcodec_receive_frame(dec, frame) >= 0 {
                        if frames == 0 {
                            let pix =
                                std::mem::transmute::<i32, ffi::AVPixelFormat>((*frame).format);
                            println!(
                                "frame pertama: {}x{}, format piksel {}",
                                (*frame).width,
                                (*frame).height,
                                text(ffi::av_get_pix_fmt_name(pix))
                            );
                        }
                        frames += 1;
                        ffi::av_frame_unref(frame);
                    }
                }
            }
            ffi::av_packet_unref(pkt);
        }
        ffi::avcodec_send_packet(dec, std::ptr::null());
        while ffi::avcodec_receive_frame(dec, frame) >= 0 {
            frames += 1;
            ffi::av_frame_unref(frame);
        }

        let elapsed = start.elapsed().as_secs_f64();
        let media_secs = frames as f64 / fps;
        println!(
            "decode: {} frame dalam {:.2} dtk = {:.1} fps = {:.2}x waktu nyata",
            frames,
            elapsed,
            frames as f64 / elapsed,
            media_secs / elapsed
        );

        ffi::av_frame_free(&mut frame);
        ffi::av_packet_free(&mut pkt);
        ffi::avcodec_free_context(&mut dec);
        ffi::avformat_close_input(&mut ctx);
    }
    Ok(())
}

fn main() {
    let path = match std::env::args().nth(1) {
        Some(p) => p,
        None => {
            eprintln!("pemakaian: ffmpeg_probe <klip.mov>");
            std::process::exit(2);
        }
    };
    unsafe {
        ffi::av_log_set_level(ffi::AV_LOG_ERROR as i32);
    }
    let licensed = check_license();
    if let Err(e) = probe(&path) {
        eprintln!("{e}");
        std::process::exit(1);
    }
    if !licensed {
        std::process::exit(3);
    }
}

//! Manual T-002 PoC runner.
//!
//! Usage:
//! `cargo run -p fetchly --example yt_dlp_poc -- <youtube-url>`

use fetchly_lib::adapters::yt_dlp::fetch_video_metadata;

#[tokio::main]
async fn main() {
    let Some(url) = std::env::args().nth(1) else {
        eprintln!("usage: cargo run -p fetchly --example yt_dlp_poc -- <youtube-url>");
        std::process::exit(2);
    };

    match fetch_video_metadata(&url).await {
        Ok(metadata) => {
            println!("id: {}", metadata.id);
            println!("title: {}", metadata.title);
            println!(
                "channel: {}",
                metadata.channel.as_deref().unwrap_or("(unknown)")
            );
            println!(
                "duration: {}",
                metadata
                    .duration_seconds
                    .map(|seconds| format!("{seconds}s"))
                    .unwrap_or_else(|| "(unknown)".to_owned())
            );
            println!("formats: {}", metadata.formats.len());
            for format in metadata.formats.iter().take(5) {
                println!(
                    "  - {} ext={:?} {}x{} vcodec={:?} acodec={:?}",
                    format.format_id,
                    format.ext,
                    format.width.unwrap_or(0),
                    format.height.unwrap_or(0),
                    format.video_codec,
                    format.audio_codec
                );
            }
        }
        Err(error) => {
            eprintln!("engine error: {} ({})", error, error.code());
            std::process::exit(1);
        }
    }
}

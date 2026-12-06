use std::path::PathBuf;
use std::sync::Arc;

use por_data::{GameData, ImageCache, REPOE_POE2_BASE_URL};
use por_web::{AppState, router};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "por_web=info,por_data=info".into()),
        )
        .init();

    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());

    let data_dir = PathBuf::from(env("POR_DATA_DIR").unwrap_or_else(|| "data_cache".into()));
    let addr = env("POR_WEB_ADDR").unwrap_or_else(|| "0.0.0.0:8080".into());
    let image_cache_dir = env("POR_IMAGE_CACHE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| data_dir.join("images"));
    // By default the UI loads art through this server's `/img` cache. Set
    // POR_IMAGE_BASE_URL to point straight at RePoE or your own CDN instead.
    let image_base_url = env("POR_IMAGE_BASE_URL").unwrap_or_else(|| "/img".into());

    let data = Arc::new(GameData::load_or_builtin(&data_dir));
    let images = ImageCache::with_upstream(
        &image_cache_dir,
        &env("POR_IMAGE_UPSTREAM").unwrap_or_else(|| REPOE_POE2_BASE_URL.into()),
    )?;

    let app = router(AppState {
        data,
        images,
        image_base_url,
    });

    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!(%addr, cache = %image_cache_dir.display(), "por-web listening");
    axum::serve(listener, app).await?;
    Ok(())
}

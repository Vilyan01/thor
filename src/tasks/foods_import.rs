use std::{io::Cursor, time::Duration};

use loco_rs::prelude::*;
use zip::ZipArchive;

use crate::{
    data::settings::NutritionSettings,
    models::foods::{self, read_fdc, Draft},
};

const TIMEOUT: Duration = Duration::from_secs(300);

pub struct FoodsImport;
#[async_trait]
impl Task for FoodsImport {
    fn task(&self) -> TaskInfo {
        TaskInfo {
            name: "foods:import".to_string(),
            detail: "Import foods from USDA FoodData Central: the datasets in the config, or one downloaded file (.zip or .json).\nUsage:\ncargo loco task foods:import\ncargo loco task foods:import file:path/to/foods.zip".to_string(),
        }
    }
    async fn run(&self, app_context: &AppContext, vars: &task::Vars) -> Result<()> {
        if let Ok(path) = vars.cli_arg("file") {
            let bytes = std::fs::read(path).or_err_with(|| format!("could not read {path}"))?;
            return import(app_context, path, &bytes).await;
        }

        let settings = NutritionSettings::from_config(&app_context.config)?;
        let client = reqwest::Client::builder()
            .user_agent(&settings.user_agent)
            .timeout(TIMEOUT)
            .build()
            .or_err("could not create the HTTP client")?;
        for url in &settings.foods.datasets {
            let bytes = download(&client, url)
                .await
                .or_err_with(|| format!("could not download {url}"))?;
            import(app_context, url, &bytes).await?;
        }
        Ok(())
    }
}

async fn download(client: &reqwest::Client, url: &str) -> reqwest::Result<Vec<u8>> {
    let response = client.get(url).send().await?.error_for_status()?;
    Ok(response.bytes().await?.into())
}

async fn import(ctx: &AppContext, source: &str, bytes: &[u8]) -> Result<()> {
    let (drafts, skipped) =
        read(bytes).or_err_with(|| format!("could not read foods from {source}"))?;
    let imported = foods::Model::upsert_all(&ctx.db, &drafts).await?;
    println!("{source}: {imported} foods imported, {skipped} skipped (incomplete macros)");
    Ok(())
}

/// Reads the JSON itself, or the first JSON file of a zip archive.
fn read(bytes: &[u8]) -> Result<(Vec<Draft>, usize)> {
    if !bytes.starts_with(b"PK") {
        return read_fdc(bytes);
    }
    let mut archive = ZipArchive::new(Cursor::new(bytes)).or_err("not a zip archive")?;
    let name = archive
        .file_names()
        .filter_map(std::result::Result::ok)
        .find(|name| name.ends_with(".json"))
        .map(std::borrow::Cow::into_owned)
        .ok_or_else(|| Error::string("the zip archive holds no .json file"))?;
    let file = archive
        .by_name(&name)
        .or_err_with(|| format!("could not open {name}"))?;
    read_fdc(file)
}

use anyhow::{anyhow, Context, Result};
use clap::Parser;
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::Path;

#[derive(Parser, Debug)]
#[command(name = "NeoDB Sync", version = "1.0")]
struct Args {
    #[arg(short, long)]
    token: Option<String>,

    #[arg(short, long, default_value = "movies.toml")]
    path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Movie {
    pub index: u32,
    pub name: String,
    pub date: String,
    pub score: u8,
    pub url: String,
}

#[derive(Serialize, Deserialize, Default)]
struct MovieList {
    #[serde(default)]
    movies: Vec<Movie>,
}

#[derive(Deserialize)]
struct ApiResponse {
    data: Vec<ApiItem>,
    pages: u32,
    count: u32,
}

#[derive(Deserialize)]
struct ApiItem {
    item: ApiItemData,
    created_time: String,
    rating_grade: Option<u8>,
}

#[derive(Deserialize)]
struct ApiItemData {
    title: String,
    id: String,
}

const API_BASE: &str = "https://neodb.social/api/me/shelf/complete";

fn prompt(msg: &str) -> String {
    print!("{}", msg);
    io::stdout().flush().unwrap();
    let mut input = String::new();
    io::stdin().read_line(&mut input).unwrap();
    input.trim().to_string()
}

fn fetch_info(client: &Client, token: &str) -> Result<(u32, u32)> {
    let url = format!("{}?category=movie&page=1", API_BASE);
    let resp = client
        .get(&url)
        .header("Authorization", format!("Bearer {}", token))
        .send()
        .context("Failed to connect to NeoDB")?;

    if !resp.status().is_success() {
        return Err(anyhow!("API Error: {}", resp.status()));
    }

    let api: ApiResponse = resp.json()?;
    Ok((api.count, api.pages))
}

fn fetch_movies(
    client: &Client,
    token: &str,
    limit: usize,
    total_pages: u32,
) -> Result<Vec<Movie>> {
    let mut movies = Vec::new();
    let mut page = 1;
    let bar_width = 20;

    loop {
        let progress = movies.len().min(limit);
        let filled = (progress * bar_width) / limit.max(1);
        let empty = bar_width - filled;
        let bar = format!("{}{}", "█".repeat(filled), "░".repeat(empty));

        print!("\r:: fetching: [{}] {}/{}", bar, progress, limit);
        io::stdout().flush().unwrap();

        let url = format!("{}?category=movie&page={}", API_BASE, page);
        let resp = client
            .get(&url)
            .header("Authorization", format!("Bearer {}", token))
            .send()?;

        if !resp.status().is_success() {
            return Err(anyhow!("API Error: {}", resp.status()));
        }

        let api: ApiResponse = resp.json()?;
        for item in api.data {
            if let Some(m) = parse_movie(&item) {
                movies.push(m);
            }
        }

        if movies.len() >= limit || page >= total_pages {
            break;
        }
        page += 1;
    }

    println!(
        "\r:: fetching: [{}] {}/{}   ",
        "█".repeat(bar_width),
        limit,
        limit
    );
    movies.truncate(limit);
    Ok(movies)
}

fn parse_movie(item: &ApiItem) -> Option<Movie> {
    let name = item.item.title.trim().to_string();
    let url = item.item.id.trim().to_string();
    let date = item.created_time.get(..10)?.to_string();
    let score = item.rating_grade.map(|g| g / 2).unwrap_or(0);

    if name.is_empty() || url.is_empty() {
        return None;
    }
    Some(Movie {
        name,
        url,
        date,
        score,
        index: 0,
    })
}

fn load_movies(path: &str) -> Result<Vec<Movie>> {
    let path_obj = Path::new(path);
    if !path_obj.exists() {
        return Ok(Vec::new());
    }
    let content = fs::read_to_string(path_obj)?;
    if content.trim().is_empty() {
        return Ok(Vec::new());
    }
    let list: MovieList = toml::from_str(&content)?;
    Ok(list.movies)
}

fn save_movies(path: &str, movies: &[Movie]) -> Result<()> {
    let list = MovieList {
        movies: movies.to_vec(),
    };
    fs::write(path, toml::to_string(&list)?)?;
    Ok(())
}

fn assign_index(movies: &mut [Movie]) {
    movies.sort_by(|a, b| match a.date.cmp(&b.date) {
        std::cmp::Ordering::Equal => a.index.cmp(&b.index),
        other => other,
    });

    let mut current_max = movies.iter().map(|m| m.index).max().unwrap_or(0);

    for m in movies.iter_mut() {
        if m.index == 0 {
            current_max += 1;
            m.index = current_max;
        }
    }

    movies.sort_by(|a, b| b.date.cmp(&a.date));
}

fn main() -> Result<()> {
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            dotenvy::from_path(exe_dir.join(".env")).ok();
        }
    }
    dotenvy::dotenv().ok();

    let args = Args::parse();

    let token = args
        .token
        .or_else(|| env::var("NEODB_TOKEN").ok())
        .ok_or_else(|| anyhow!("Missing Token! Use -t or set NEODB_TOKEN in .env"))?;

    let file_path = if args.path != "movies.toml" {
        args.path
    } else {
        env::var("NEODB_FILE_PATH").unwrap_or(args.path)
    };

    println!("╭────────────────────────╮");
    println!("│    NeoDB Films Sync    │");
    println!("╰────────────────────────╯\n");

    let client = Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()?;

    print!(":: checking... ");
    io::stdout().flush().unwrap();
    let (remote_count, pages) = fetch_info(&client, &token)?;
    println!("ok");

    let mut local = load_movies(&file_path)?;
    let local_count = local.len();
    let diff = remote_count as isize - local_count as isize;

    println!(
        "   remote: {} | local: {} | diff: {}",
        remote_count, local_count, diff
    );

    if diff <= 0 {
        println!("   (local up to date or ahead)\n");
    } else {
        println!("   (found {} new movies)\n", diff);
    }

    let input = prompt(&format!(
        ":: fetch amount [default {}/full]: ",
        if diff > 0 { diff } else { 0 }
    ));
    let limit = match input.as_str() {
        "" => {
            if diff > 0 {
                diff as usize
            } else {
                0
            }
        }
        "full" => remote_count as usize,
        _ => input.parse().unwrap_or(0),
    };

    if limit == 0 && diff <= 0 {
        println!("\n:: nothing to do. done.");
        return Ok(());
    }

    println!("\n----------------------------------------\n");

    let fetched = fetch_movies(&client, &token, limit, pages)?;
    let existing_urls: HashSet<_> = local.iter().map(|m| m.url.clone()).collect();

    let mut added_count = 0;
    for movie in fetched {
        if !existing_urls.contains(&movie.url) {
            local.push(movie.clone());
            println!("   + {} | {} | *{}", movie.name, movie.date, movie.score);
            added_count += 1;
        }
    }

    assign_index(&mut local);
    save_movies(&file_path, &local)?;

    println!("\n:: result: {} (+{})", local.len(), added_count);
    println!(":: done");
    Ok(())
}

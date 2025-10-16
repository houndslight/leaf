use clap::{Parser, Subcommand, ValueEnum};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::fs;
use std::sync::Arc;
use tokio::sync::RwLock;
use anyhow::{Result, Context};
use tera::Tera;
use pulldown_cmark::{Parser as MdParser, html};
use axum::{
    Router,
    extract::{State, Json},
    response::{Html, IntoResponse},
    http::StatusCode,
};
use tower_http::services::ServeDir;
use tower_http::cors::CorsLayer;
use notify::{Watcher, RecursiveMode, Event};
use std::sync::mpsc::channel;
use std::process::Command;

#[derive(Parser)]
#[command(name = "leaf")]
#[command(about = "A next-gen static site builder for designers", long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    New { 
        name: String,
        #[arg(short, long)]
        framework: Option<Framework>,
        #[arg(long)]
        typescript: bool,
        #[arg(long)]
        tailwind: bool,
    },
    Build,
    Dev {
        #[arg(short, long, default_value = "3000")]
        port: u16,
    },
    Create {
        #[arg(value_name = "TYPE")]
        content_type: String,
        #[arg(value_name = "NAME")]
        name: String,
    },
}

#[derive(Debug, Clone, ValueEnum)]
enum Framework {
    React,
    Vue,
    Svelte,
    Solid,
    Vanilla,
    Astro,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct FrontMatter {
    title: String,
    date: Option<String>,
    author: Option<String>,
    description: Option<String>,
    tags: Option<Vec<String>>,
    layout: Option<String>,
    component: Option<String>,
}

#[derive(Debug, Serialize, Clone)]
struct Page {
    frontmatter: FrontMatter,
    content: String,
    slug: String,
    url: String,
    raw_markdown: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct SiteConfig {
    title: String,
    description: String,
    url: String,
    author: String,
    framework: Option<String>,
    typescript: bool,
    tailwind: bool,
}

struct LeafBuilder {
    source_dir: PathBuf,
    output_dir: PathBuf,
    template_dir: PathBuf,
    config: SiteConfig,
}

#[derive(Clone)]
struct AppState {
    pages: Arc<RwLock<Vec<Page>>>,
    config: Arc<RwLock<SiteConfig>>,
    builder: Arc<RwLock<LeafBuilder>>,
}

impl LeafBuilder {
    fn new() -> Result<Self> {
        let source_dir = PathBuf::from("content");
        let output_dir = PathBuf::from("public");
        let template_dir = PathBuf::from("templates");
        
        let config_path = PathBuf::from("leaf.json");
        let config = if config_path.exists() {
            let config_str = fs::read_to_string(&config_path)?;
            serde_json::from_str(&config_str)?
        } else {
            SiteConfig {
                title: "My Leaf Site".to_string(),
                description: "A beautiful site built with leaf".to_string(),
                url: "https://example.com".to_string(),
                author: "Anonymous".to_string(),
                framework: None,
                typescript: false,
                tailwind: false,
            }
        };
        
        Ok(Self {
            source_dir,
            output_dir,
            template_dir,
            config,
        })
    }
    
    fn build(&self) -> Result<()> {
        println!("Building your site...");
        
        if let Some(framework) = &self.config.framework {
            return self.build_framework(framework);
        }
        
        if self.output_dir.exists() {
            fs::remove_dir_all(&self.output_dir)?;
        }
        fs::create_dir_all(&self.output_dir)?;
        
        let mut tera = Tera::new(&format!("{}/**/*.html", self.template_dir.display()))?;
        tera.autoescape_on(vec![]);
        
        let pages = self.collect_pages()?;
        
        for page in &pages {
            self.render_page(&tera, page)?;
        }
        
        self.render_index(&tera, &pages)?;
        self.copy_static_files()?;
        
        println!("Build complete! Output in ./public");
        Ok(())
    }
    
    fn build_framework(&self, framework: &str) -> Result<()> {
        println!("Building {} project...", framework);
        
        let build_cmd = "npm run build";
        
        let output = Command::new("sh")
            .arg("-c")
            .arg(build_cmd)
            .output()?;
        
        if !output.status.success() {
            anyhow::bail!("Build failed: {}", String::from_utf8_lossy(&output.stderr));
        }
        
        println!("Build complete! Output in ./dist or ./public");
        Ok(())
    }
    
    fn collect_pages(&self) -> Result<Vec<Page>> {
        let mut pages = Vec::new();
        
        if !self.source_dir.exists() {
            return Ok(pages);
        }
        
        for entry in walkdir::WalkDir::new(&self.source_dir)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("md"))
        {
            let path = entry.path();
            let raw_content = fs::read_to_string(path)?;
            
            let (frontmatter, markdown) = self.parse_markdown(&raw_content)?;
            
            let parser = MdParser::new(&markdown);
            let mut html_content = String::new();
            html::push_html(&mut html_content, parser);
            
            let slug = path.file_stem().unwrap().to_str().unwrap().to_string();
            let url = format!("/{}.html", slug);
            
            pages.push(Page {
                frontmatter,
                content: html_content,
                slug,
                url,
                raw_markdown: raw_content,
            });
        }
        
        Ok(pages)
    }
    
    fn parse_markdown(&self, content: &str) -> Result<(FrontMatter, String)> {
        if content.starts_with("---") {
            let parts: Vec<&str> = content.splitn(3, "---").collect();
            if parts.len() >= 3 {
                let frontmatter: FrontMatter = serde_json::from_str(parts[1].trim())
                    .or_else(|_| serde_yaml::from_str(parts[1].trim()))
                    .context("Failed to parse frontmatter")?;
                return Ok((frontmatter, parts[2].trim().to_string()));
            }
        }
        
        let default_frontmatter = FrontMatter {
            title: "Untitled".to_string(),
            date: None,
            author: None,
            description: None,
            tags: None,
            layout: None,
            component: None,
        };
        
        Ok((default_frontmatter, content.to_string()))
    }
    
    fn render_page(&self, tera: &Tera, page: &Page) -> Result<()> {
        let mut context = tera::Context::new();
        context.insert("page", &page);
        context.insert("site", &self.config);
        
        let template_name = page.frontmatter.layout.as_ref()
            .map(|s| format!("{}.html", s))
            .unwrap_or_else(|| "page.html".to_string());
        
        let rendered = tera.render(&template_name, &context)
            .unwrap_or_else(|_| {
                format!(
                    "<!DOCTYPE html><html><head><title>{}</title></head><body><h1>{}</h1><div>{}</div></body></html>",
                    page.frontmatter.title,
                    page.frontmatter.title,
                    page.content
                )
            });
        
        let output_path = self.output_dir.join(format!("{}.html", page.slug));
        fs::write(output_path, rendered)?;
        Ok(())
    }
    
    fn render_index(&self, tera: &Tera, pages: &[Page]) -> Result<()> {
        let mut context = tera::Context::new();
        context.insert("pages", pages);
        context.insert("site", &self.config);
        
        let rendered = tera.render("index.html", &context)
            .unwrap_or_else(|_| {
                let mut html = String::from("<!DOCTYPE html><html><head><title>Home</title></head><body><h1>Welcome</h1><ul>");
                for page in pages {
                    html.push_str(&format!("<li><a href=\"{}\">{}</a></li>", page.url, page.frontmatter.title));
                }
                html.push_str("</ul></body></html>");
                html
            });
        
        let output_path = self.output_dir.join("index.html");
        fs::write(output_path, rendered)?;
        Ok(())
    }
    
    fn copy_static_files(&self) -> Result<()> {
        let static_dir = PathBuf::from("static");
        if static_dir.exists() {
            for entry in walkdir::WalkDir::new(&static_dir) {
                let entry = entry?;
                if entry.file_type().is_file() {
                    let rel_path = entry.path().strip_prefix(&static_dir)?;
                    let dest_path = self.output_dir.join(rel_path);
                    if let Some(parent) = dest_path.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    fs::copy(entry.path(), dest_path)?;
                }
            }
        }
        Ok(())
    }
}

fn init_project(name: &str, framework: Option<Framework>, typescript: bool, tailwind: bool) -> Result<()> {
    println!("Creating new leaf project: {}", name);
    
    let project_dir = PathBuf::from(name);
    fs::create_dir_all(&project_dir)?;
    
    match framework {
        Some(Framework::React) => init_react_project(&project_dir, typescript, tailwind)?,
        Some(Framework::Vue) => init_vue_project(&project_dir, typescript, tailwind)?,
        Some(Framework::Svelte) => init_svelte_project(&project_dir, typescript, tailwind)?,
        Some(Framework::Solid) => init_solid_project(&project_dir, typescript, tailwind)?,
        Some(Framework::Astro) => init_astro_project(&project_dir, typescript, tailwind)?,
        Some(Framework::Vanilla) | None => init_vanilla_project(&project_dir, typescript, tailwind)?,
    }
    
    println!("\n✨ Project created successfully!");
    println!("\nNext steps:");
    println!("  cd {}", name);
    if framework.is_some() && matches!(framework, Some(Framework::React) | Some(Framework::Vue) | Some(Framework::Svelte) | Some(Framework::Solid) | Some(Framework::Astro)) {
        println!("  npm install");
        println!("  npm run dev");
    } else if typescript || tailwind {
        println!("  npm install");
        println!("  npm run dev");
    } else {
        println!("  leaf dev");
    }
    Ok(())
}

fn init_react_project(project_dir: &Path, typescript: bool, tailwind: bool) -> Result<()> {
    let ext = if typescript { "tsx" } else { "jsx" };
    
    fs::create_dir_all(project_dir.join("src/components"))?;
    fs::create_dir_all(project_dir.join("src/pages"))?;
    fs::create_dir_all(project_dir.join("public"))?;
    fs::create_dir_all(project_dir.join("content"))?;
    
    // Package.json
    let package_json = format!("{{
  \"name\": \"{}\",
  \"private\": true,
  \"version\": \"0.1.0\",
  \"type\": \"module\",
  \"scripts\": {{
    \"dev\": \"vite\",
    \"build\": \"{}vite build\",
    \"preview\": \"vite preview\"
  }},
  \"dependencies\": {{
    \"react\": \"^18.3.1\",
    \"react-dom\": \"^18.3.1\",
    \"react-router-dom\": \"^6.22.0\"{}
  }},
  \"devDependencies\": {{
    \"@types/react\": \"^18.3.3\",
    \"@types/react-dom\": \"^18.3.0\",
    \"@vitejs/plugin-react\": \"^4.2.1\",
    \"vite\": \"^5.2.0\"{}{}
  }}
}}",
        project_dir.file_name().unwrap().to_str().unwrap(),
        if typescript { "tsc && " } else { "" },
        if tailwind { ",\"tailwindcss\": \"^3.4.1\"" } else { "" },
        if typescript { ",\"typescript\": \"^5.4.5\"" } else { "" },
        if tailwind { ",\"postcss\": \"^8.4.35\",\"autoprefixer\": \"^10.4.17\"" } else { "" }
    );
    fs::write(project_dir.join("package.json"), package_json)?;
    
    // Vite config
    let vite_config = if typescript { VITE_CONFIG_TS } else { VITE_CONFIG_JS };
    fs::write(project_dir.join(format!("vite.config.{}", if typescript { "ts" } else { "js" })), vite_config)?;
    
    // TypeScript config
    if typescript {
        fs::write(project_dir.join("tsconfig.json"), TSCONFIG_REACT)?;
    }
    
    // Tailwind config
    if tailwind {
        fs::write(project_dir.join("tailwind.config.js"), TAILWIND_CONFIG)?;
        fs::write(project_dir.join("postcss.config.js"), POSTCSS_CONFIG)?;
    }
    
    // Main entry
    let main_content = match (typescript, tailwind) {
        (true, true) => REACT_MAIN_TS_TAILWIND,
        (true, false) => REACT_MAIN_TS,
        (false, true) => REACT_MAIN_JSX_TAILWIND,
        (false, false) => REACT_MAIN_JSX,
    };
    fs::write(project_dir.join(format!("src/main.{}", ext)), main_content)?;
    
    // App component
    let app_content = match (typescript, tailwind) {
        (true, true) => REACT_APP_TSX_TAILWIND,
        (true, false) => REACT_APP_TSX,
        (false, true) => REACT_APP_JSX_TAILWIND,
        (false, false) => REACT_APP_JSX,
    };
    fs::write(project_dir.join(format!("src/App.{}", ext)), app_content)?;
    
    // Sample page components
    fs::write(project_dir.join(format!("src/pages/Home.{}", ext)), 
        if tailwind { REACT_HOME_TAILWIND } else { REACT_HOME })?;
    fs::write(project_dir.join(format!("src/pages/About.{}", ext)), 
        if tailwind { REACT_ABOUT_TAILWIND } else { REACT_ABOUT })?;
    
    // HTML
    fs::write(project_dir.join("index.html"), REACT_INDEX_HTML)?;
    
    // CSS
    if tailwind {
        fs::write(project_dir.join("src/index.css"), TAILWIND_BASE_CSS)?;
    } else {
        fs::write(project_dir.join("src/index.css"), DEFAULT_CSS)?;
    }
    
    // Leaf config
    let config = SiteConfig {
        title: project_dir.file_name().unwrap().to_str().unwrap().to_string(),
        description: "A React site built with Leaf".to_string(),
        url: "https://example.com".to_string(),
        author: "Anonymous".to_string(),
        framework: Some("react".to_string()),
        typescript,
        tailwind,
    };
    fs::write(project_dir.join("leaf.json"), serde_json::to_string_pretty(&config)?)?;
    
    // Sample content
    fs::write(project_dir.join("content/hello.md"), DEFAULT_CONTENT)?;
    
    Ok(())
}

fn init_vanilla_project(project_dir: &Path, typescript: bool, tailwind: bool) -> Result<()> {
    fs::create_dir_all(project_dir.join("content"))?;
    fs::create_dir_all(project_dir.join("templates"))?;
    fs::create_dir_all(project_dir.join("static"))?;
    
    if typescript || tailwind {
        fs::create_dir_all(project_dir.join("src"))?;
        
        let package_json = format!("{{
  \"name\": \"{}\",
  \"private\": true,
  \"version\": \"0.1.0\",
  \"type\": \"module\",
  \"scripts\": {{
    \"dev\": \"vite\",
    \"build\": \"{}vite build\",
    \"preview\": \"vite preview\"
  }},
  \"devDependencies\": {{
    \"vite\": \"^5.2.0\"{}{}
  }}
}}",
            project_dir.file_name().unwrap().to_str().unwrap(),
            if typescript { "tsc && " } else { "" },
            if typescript { ",\"typescript\": \"^5.4.5\"" } else { "" },
            if tailwind { ",\"tailwindcss\": \"^3.4.1\",\"postcss\": \"^8.4.35\",\"autoprefixer\": \"^10.4.17\"" } else { "" }
        );
        fs::write(project_dir.join("package.json"), package_json)?;
        fs::write(project_dir.join("vite.config.js"), VANILLA_VITE_CONFIG)?;
        
        if typescript {
            fs::write(project_dir.join("tsconfig.json"), TSCONFIG_VANILLA)?;
            fs::write(project_dir.join("src/main.ts"), VANILLA_MAIN_TS)?;
        } else {
            fs::write(project_dir.join("src/main.js"), VANILLA_MAIN_JS)?;
        }
        
        if tailwind {
            fs::write(project_dir.join("tailwind.config.js"), TAILWIND_CONFIG)?;
            fs::write(project_dir.join("postcss.config.js"), POSTCSS_CONFIG)?;
            fs::write(project_dir.join("src/style.css"), TAILWIND_BASE_CSS)?;
        } else {
            fs::write(project_dir.join("src/style.css"), DEFAULT_CSS)?;
        }
        
        fs::write(project_dir.join("index.html"), VANILLA_INDEX_HTML)?;
    } else {
        let config = SiteConfig {
            title: project_dir.file_name().unwrap().to_str().unwrap().to_string(),
            description: "A beautiful site built with leaf".to_string(),
            url: "https://example.com".to_string(),
            author: "Anonymous".to_string(),
            framework: None,
            typescript: false,
            tailwind: false,
        };
        
        fs::write(project_dir.join("leaf.json"), serde_json::to_string_pretty(&config)?)?;
        fs::write(project_dir.join("templates/index.html"), DEFAULT_INDEX)?;
        fs::write(project_dir.join("templates/page.html"), DEFAULT_PAGE)?;
        fs::write(project_dir.join("content/hello.md"), DEFAULT_CONTENT)?;
        fs::write(project_dir.join("static/style.css"), DEFAULT_CSS)?;
    }
    
    let config = SiteConfig {
        title: project_dir.file_name().unwrap().to_str().unwrap().to_string(),
        description: "A beautiful site built with leaf".to_string(),
        url: "https://example.com".to_string(),
        author: "Anonymous".to_string(),
        framework: if typescript || tailwind { Some("vanilla".to_string()) } else { None },
        typescript,
        tailwind,
    };
    fs::write(project_dir.join("leaf.json"), serde_json::to_string_pretty(&config)?)?;
    
    Ok(())
}

fn create_content(content_type: &str, name: &str) -> Result<()> {
    let content_dir = PathBuf::from("content");
    fs::create_dir_all(&content_dir)?;
    
    let filename = format!("{}.md", name);
    let filepath = content_dir.join(&filename);
    
    let title = name.replace("-", " ").replace("_", " ");
    let template = match content_type {
        "post" => format!(
            "---\n{{\n  \"title\": \"{}\",\n  \"date\": \"{}\",\n  \"author\": \"Author Name\",\n  \"tags\": [\"tag1\", \"tag2\"]\n}}\n---\n\n# {}\n\nYour content goes here...\n",
            title, chrono::Local::now().format("%Y-%m-%d"), title
        ),
        _ => format!(
            "---\n{{\n  \"title\": \"{}\"\n}}\n---\n\n# {}\n\nYour content goes here...\n",
            title, title
        )
    };
    
    fs::write(&filepath, template)?;
    println!("Created: {}", filepath.display());
    Ok(())
}

async fn editor_handler() -> impl IntoResponse {
    Html(EDITOR_HTML)
}

async fn api_pages(State(state): State<AppState>) -> impl IntoResponse {
    let pages = state.pages.read().await;
    Json(pages.clone())
}

#[derive(Deserialize)]
struct SavePageRequest {
    slug: String,
    content: String,
}

async fn api_save_page(State(state): State<AppState>, Json(req): Json<SavePageRequest>) -> impl IntoResponse {
    let filepath = PathBuf::from("content").join(format!("{}.md", req.slug));
    
    match fs::write(&filepath, &req.content) {
        Ok(_) => {
            let builder = state.builder.read().await;
            if let Err(e) = builder.build() {
                return (StatusCode::INTERNAL_SERVER_ERROR, format!("Build failed: {}", e));
            }
            if let Ok(new_pages) = builder.collect_pages() {
                let mut pages = state.pages.write().await;
                *pages = new_pages;
            }
            (StatusCode::OK, "Saved successfully".to_string())
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("Failed to save: {}", e))
    }
}

async fn run_dev_server(port: u16) -> Result<()> {
    println!("Starting dev server on http://localhost:{}", port);
    println!("Visual editor: http://localhost:{}/editor", port);
    println!("Hot reload enabled!\n");
    
    let builder = LeafBuilder::new()?;
    builder.build()?;
    
    let pages = builder.collect_pages()?;
    let config = builder.config.clone();
    
    let state = AppState {
        pages: Arc::new(RwLock::new(pages)),
        config: Arc::new(RwLock::new(config)),
        builder: Arc::new(RwLock::new(builder)),
    };
    
    let state_clone = state.clone();
    tokio::spawn(async move {
        let (tx, rx) = channel();
        let mut watcher = notify::recommended_watcher(move |res: Result<Event, _>| {
            if res.is_ok() {
                let _ = tx.send(());
            }
        }).unwrap();
        
        watcher.watch(Path::new("content"), RecursiveMode::Recursive).ok();
        watcher.watch(Path::new("templates"), RecursiveMode::Recursive).ok();
        
        loop {
            if rx.recv().is_ok() {
                tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
                println!("Changes detected, rebuilding...");
                let builder = state_clone.builder.read().await;
                if let Err(e) = builder.build() {
                    eprintln!("Build failed: {}", e);
                } else {
                    if let Ok(new_pages) = builder.collect_pages() {
                        let mut pages = state_clone.pages.write().await;
                        *pages = new_pages;
                        println!("Rebuild complete!");
                    }
                }
            }
        }
    });
    
    let app = Router::new()
        .route("/editor", axum::routing::get(editor_handler))
        .route("/api/pages", axum::routing::get(api_pages))
        .route("/api/save", axum::routing::post(api_save_page))
        .nest_service("/", ServeDir::new("public"))
        .layer(CorsLayer::permissive())
        .with_state(state);
    
    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{}", port)).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    
    match cli.command {
        Commands::New { name, framework, typescript, tailwind } => {
            init_project(&name, framework, typescript, tailwind)?
        },
        Commands::Build => LeafBuilder::new()?.build()?,
        Commands::Dev { port } => run_dev_server(port).await?,
        Commands::Create { content_type, name } => create_content(&content_type, &name)?,
    }
    Ok(())
}

// ===== TEMPLATES =====

const DEFAULT_INDEX: &str = r#"<!DOCTYPE html>
<html lang="en">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <title>{{ site.title }}</title>
    <link rel="stylesheet" href="/style.css">
</head>
<body>
    <header>
        <h1>{{ site.title }}</h1>
        <p>{{ site.description }}</p>
    </header>
    <main>
        <h2>Pages</h2>
        <ul>
        {% for page in pages %}
            <li>
                <a href="{{ page.url }}">{{ page.frontmatter.title }}</a>
                {% if page.frontmatter.date %}
                    <small>{{ page.frontmatter.date }}</small>
                {% endif %}
            </li>
        {% endfor %}
        </ul>
    </main>
</body>
</html>"#;

const DEFAULT_PAGE: &str = r#"<!DOCTYPE html>
<html lang="en">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <title>{{ page.frontmatter.title }} - {{ site.title }}</title>
    <link rel="stylesheet" href="/style.css">
</head>
<body>
    <header>
        <nav><a href="/">Back to home</a></nav>
    </header>
    <main>
        <article>
            <h1>{{ page.frontmatter.title }}</h1>
            {% if page.frontmatter.date %}
                <time>{{ page.frontmatter.date }}</time>
            {% endif %}
            <div class="content">
                {{ page.content | safe }}
            </div>
        </article>
    </main>
</body>
</html>"#;

const DEFAULT_CONTENT: &str = r#"---
{
  "title": "Hello World",
  "date": "2025-01-15",
  "description": "My first leaf page"
}
---

# Welcome to leaf

This is your first page. Edit this file in `content/hello.md` to get started.

## Features

- Lightning fast builds
- Beautiful templates
- Markdown support
- Hot reload in dev mode

Start editing and see your changes live!"#;

const DEFAULT_CSS: &str = r#"* {
  margin: 0;
  padding: 0;
  box-sizing: border-box;
}

body {
  font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif;
  line-height: 1.6;
  color: #1a1a1a;
  background: #fafafa;
  padding: 2rem;
  max-width: 800px;
  margin: 0 auto;
}

h1 {
  font-weight: 300;
  margin-bottom: 1rem;
  color: #2d5016;
}

h2 {
  margin-top: 2rem;
  margin-bottom: 0.5rem;
}

a {
  color: #2d5016;
  text-decoration: none;
}

a:hover {
  text-decoration: underline;
}

ul {
  list-style: none;
}

li {
  padding: 0.5rem 0;
  border-bottom: 1px solid #e0e0e0;
}

time, small {
  color: #666;
  font-size: 0.875rem;
}

article {
  background: white;
  padding: 2rem;
  border-radius: 8px;
  box-shadow: 0 1px 3px rgba(0,0,0,0.1);
}

.content {
  margin-top: 2rem;
}

.content img {
  max-width: 100%;
  height: auto;
  border-radius: 4px;
}

code {
  background: #f5f5f5;
  padding: 0.2rem 0.4rem;
  border-radius: 3px;
  font-family: 'Monaco', 'Courier New', monospace;
  font-size: 0.9em;
}

pre {
  background: #1a1a1a;
  color: #f5f5f5;
  padding: 1rem;
  border-radius: 4px;
  overflow-x: auto;
  margin: 1rem 0;
}

pre code {
  background: none;
  padding: 0;
}"#;

const VITE_CONFIG_JS: &str = r#"import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'

export default defineConfig({
  plugins: [react()],
})"#;

const VITE_CONFIG_TS: &str = r#"import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'

export default defineConfig({
  plugins: [react()],
})"#;

const TSCONFIG_REACT: &str = r#"{
  "compilerOptions": {
    "target": "ES2020",
    "useDefineForClassFields": true,
    "lib": ["ES2020", "DOM", "DOM.Iterable"],
    "module": "ESNext",
    "skipLibCheck": true,
    "moduleResolution": "bundler",
    "allowImportingTsExtensions": true,
    "resolveJsonModule": true,
    "isolatedModules": true,
    "noEmit": true,
    "jsx": "react-jsx",
    "strict": true,
    "noUnusedLocals": true,
    "noUnusedParameters": true,
    "noFallthroughCasesInSwitch": true
  },
  "include": ["src"],
  "references": [{ "path": "./tsconfig.node.json" }]
}"#;

const REACT_INDEX_HTML: &str = r#"<!DOCTYPE html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <link rel="icon" type="image/svg+xml" href="/vite.svg" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>Leaf React App</title>
  </head>
  <body>
    <div id="root"></div>
    <script type="module" src="/src/main.tsx"></script>
  </body>
</html>"#;

const REACT_MAIN_TS: &str = r#"import React from 'react'
import ReactDOM from 'react-dom/client'
import App from './App.tsx'
import './index.css'

ReactDOM.createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
)"#;

const REACT_MAIN_JSX: &str = r#"import React from 'react'
import ReactDOM from 'react-dom/client'
import App from './App.jsx'
import './index.css'

ReactDOM.createRoot(document.getElementById('root')).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
)"#;

const REACT_MAIN_TS_TAILWIND: &str = r#"import React from 'react'
import ReactDOM from 'react-dom/client'
import App from './App.tsx'
import './index.css'

ReactDOM.createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
)"#;

const REACT_MAIN_JSX_TAILWIND: &str = r#"import React from 'react'
import ReactDOM from 'react-dom/client'
import App from './App.jsx'
import './index.css'

ReactDOM.createRoot(document.getElementById('root')).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
)"#;

const REACT_APP_TSX: &str = r#"import { BrowserRouter, Routes, Route, Link } from 'react-router-dom'
import Home from './pages/Home'
import About from './pages/About'

function App() {
  return (
    <BrowserRouter>
      <div className="app">
        <nav className="nav">
          <h1>🍃 Leaf</h1>
          <div>
            <Link to="/">Home</Link>
            <Link to="/about">About</Link>
          </div>
        </nav>
        <Routes>
          <Route path="/" element={<Home />} />
          <Route path="/about" element={<About />} />
        </Routes>
      </div>
    </BrowserRouter>
  )
}

export default App"#;

const REACT_APP_JSX: &str = r#"import { BrowserRouter, Routes, Route, Link } from 'react-router-dom'
import Home from './pages/Home'
import About from './pages/About'

function App() {
  return (
    <BrowserRouter>
      <div className="app">
        <nav className="nav">
          <h1>🍃 Leaf</h1>
          <div>
            <Link to="/">Home</Link>
            <Link to="/about">About</Link>
          </div>
        </nav>
        <Routes>
          <Route path="/" element={<Home />} />
          <Route path="/about" element={<About />} />
        </Routes>
      </div>
    </BrowserRouter>
  )
}

export default App"#;

const REACT_APP_TSX_TAILWIND: &str = r#"import { BrowserRouter, Routes, Route, Link } from 'react-router-dom'
import Home from './pages/Home'
import About from './pages/About'

function App() {
  return (
    <BrowserRouter>
      <div className="min-h-screen bg-gradient-to-br from-green-50 to-emerald-100">
        <nav className="bg-white shadow-sm">
          <div className="max-w-6xl mx-auto px-4 py-4 flex justify-between items-center">
            <h1 className="text-2xl font-bold text-green-700">🍃 Leaf</h1>
            <div className="space-x-4">
              <Link to="/" className="text-green-600 hover:text-green-800 font-medium">Home</Link>
              <Link to="/about" className="text-green-600 hover:text-green-800 font-medium">About</Link>
            </div>
          </div>
        </nav>
        <Routes>
          <Route path="/" element={<Home />} />
          <Route path="/about" element={<About />} />
        </Routes>
      </div>
    </BrowserRouter>
  )
}

export default App"#;

const REACT_APP_JSX_TAILWIND: &str = r#"import { BrowserRouter, Routes, Route, Link } from 'react-router-dom'
import Home from './pages/Home'
import About from './pages/About'

function App() {
  return (
    <BrowserRouter>
      <div className="min-h-screen bg-gradient-to-br from-green-50 to-emerald-100">
        <nav className="bg-white shadow-sm">
          <div className="max-w-6xl mx-auto px-4 py-4 flex justify-between items-center">
            <h1 className="text-2xl font-bold text-green-700">🍃 Leaf</h1>
            <div className="space-x-4">
              <Link to="/" className="text-green-600 hover:text-green-800 font-medium">Home</Link>
              <Link to="/about" className="text-green-600 hover:text-green-800 font-medium">About</Link>
            </div>
          </div>
        </nav>
        <Routes>
          <Route path="/" element={<Home />} />
          <Route path="/about" element={<About />} />
        </Routes>
      </div>
    </BrowserRouter>
  )
}

export default App"#;

const REACT_HOME: &str = r#"function Home() {
  return (
    <main className="container">
      <h1>Welcome to Leaf</h1>
      <p className="lead">A next-gen static site builder for designers and creatives</p>
      
      <div className="features">
        <div className="feature">
          <h3>⚡ Lightning Fast</h3>
          <p>Built with Rust for incredible performance</p>
        </div>
        <div className="feature">
          <h3>🎨 Beautiful</h3>
          <p>Visual editor and modern templates</p>
        </div>
        <div className="feature">
          <h3>🔥 Hot Reload</h3>
          <p>See changes instantly as you code</p>
        </div>
      </div>
    </main>
  )
}

export default Home"#;

const REACT_HOME_TAILWIND: &str = r#"function Home() {
  return (
    <main className="max-w-6xl mx-auto px-4 py-16">
      <div className="text-center mb-16">
        <h1 className="text-6xl font-bold text-gray-900 mb-4">
          Welcome to Leaf
        </h1>
        <p className="text-2xl text-gray-600">
          A next-gen static site builder for designers and creatives
        </p>
      </div>
      
      <div className="grid md:grid-cols-3 gap-8">
        <div className="bg-white rounded-xl p-8 shadow-lg hover:shadow-xl transition-shadow">
          <div className="text-4xl mb-4">⚡</div>
          <h3 className="text-2xl font-bold text-gray-900 mb-2">Lightning Fast</h3>
          <p className="text-gray-600">Built with Rust for incredible performance</p>
        </div>
        <div className="bg-white rounded-xl p-8 shadow-lg hover:shadow-xl transition-shadow">
          <div className="text-4xl mb-4">🎨</div>
          <h3 className="text-2xl font-bold text-gray-900 mb-2">Beautiful</h3>
          <p className="text-gray-600">Visual editor and modern templates</p>
        </div>
        <div className="bg-white rounded-xl p-8 shadow-lg hover:shadow-xl transition-shadow">
          <div className="text-4xl mb-4">🔥</div>
          <h3 className="text-2xl font-bold text-gray-900 mb-2">Hot Reload</h3>
          <p className="text-gray-600">See changes instantly as you code</p>
        </div>
      </div>
    </main>
  )
}

export default Home"#;

const REACT_ABOUT: &str = r#"function About() {
  return (
    <main className="container">
      <article>
        <h1>About Leaf</h1>
        <p>
          Leaf is a modern static site generator that combines the speed of Rust
          with the elegance of modern web frameworks.
        </p>
        <h2>Features</h2>
        <ul>
          <li>Lightning-fast builds powered by Rust</li>
          <li>Support for React, Vue, Svelte, and more</li>
          <li>TypeScript support out of the box</li>
          <li>Tailwind CSS integration</li>
          <li>Hot module reloading</li>
          <li>Visual editor for content</li>
        </ul>
      </article>
    </main>
  )
}

export default About"#;

const REACT_ABOUT_TAILWIND: &str = r#"function About() {
  return (
    <main className="max-w-4xl mx-auto px-4 py-16">
      <article className="bg-white rounded-xl p-12 shadow-lg">
        <h1 className="text-4xl font-bold text-gray-900 mb-6">About Leaf</h1>
        <p className="text-lg text-gray-700 mb-8">
          Leaf is a modern static site generator that combines the speed of Rust
          with the elegance of modern web frameworks.
        </p>
        <h2 className="text-3xl font-bold text-gray-900 mb-4">Features</h2>
        <ul className="space-y-3 text-gray-700">
          <li className="flex items-start">
            <span className="text-green-600 mr-2">✓</span>
            <span>Lightning-fast builds powered by Rust</span>
          </li>
          <li className="flex items-start">
            <span className="text-green-600 mr-2">✓</span>
            <span>Support for React, Vue, Svelte, and more</span>
          </li>
          <li className="flex items-start">
            <span className="text-green-600 mr-2">✓</span>
            <span>TypeScript support out of the box</span>
          </li>
          <li className="flex items-start">
            <span className="text-green-600 mr-2">✓</span>
            <span>Tailwind CSS integration</span>
          </li>
          <li className="flex items-start">
            <span className="text-green-600 mr-2">✓</span>
            <span>Hot module reloading</span>
          </li>
          <li className="flex items-start">
            <span className="text-green-600 mr-2">✓</span>
            <span>Visual editor for content</span>
          </li>
        </ul>
      </article>
    </main>
  )
}

export default About"#;

const VUE_VITE_CONFIG: &str = r#"import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'

export default defineConfig({
  plugins: [vue()],
})"#;

const TSCONFIG_VUE: &str = r#"{
  "compilerOptions": {
    "target": "ES2020",
    "useDefineForClassFields": true,
    "module": "ESNext",
    "lib": ["ES2020", "DOM", "DOM.Iterable"],
    "skipLibCheck": true,
    "moduleResolution": "bundler",
    "allowImportingTsExtensions": true,
    "resolveJsonModule": true,
    "isolatedModules": true,
    "noEmit": true,
    "jsx": "preserve",
    "strict": true,
    "noUnusedLocals": true,
    "noUnusedParameters": true,
    "noFallthroughCasesInSwitch": true
  },
  "include": ["src/**/*.ts", "src/**/*.d.ts", "src/**/*.tsx", "src/**/*.vue"],
  "references": [{ "path": "./tsconfig.node.json" }]
}"#;

const VUE_INDEX_HTML: &str = r#"<!DOCTYPE html>
<html lang="en">
  <head>
    <meta charset="UTF-8">
    <link rel="icon" type="image/svg+xml" href="/vite.svg" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <title>Leaf Vue App</title>
  </head>
  <body>
    <div id="app"></div>
    <script type="module" src="/src/main.ts"></script>
  </body>
</html>"#;

const VUE_MAIN: &str = r#"import { createApp } from 'vue'
import { createRouter, createWebHistory } from 'vue-router'
import './style.css'
import App from './App.vue'
import Home from './views/Home.vue'

const router = createRouter({
  history: createWebHistory(),
  routes: [
    { path: '/', component: Home },
  ]
})

createApp(App).use(router).mount('#app')"#;

const VUE_MAIN_TAILWIND: &str = r#"import { createApp } from 'vue'
import { createRouter, createWebHistory } from 'vue-router'
import './style.css'
import App from './App.vue'
import Home from './views/Home.vue'

const router = createRouter({
  history: createWebHistory(),
  routes: [
    { path: '/', component: Home },
  ]
})

createApp(App).use(router).mount('#app')"#;

const VUE_APP: &str = r#"<script setup>
import { RouterView } from 'vue-router'
</script>

<template>
  <div class="app">
    <nav class="nav">
      <h1>🍃 Leaf</h1>
      <div>
        <router-link to="/">Home</router-link>
      </div>
    </nav>
    <RouterView />
  </div>
</template>

<style scoped>
.app {
  min-height: 100vh;
}

.nav {
  background: white;
  padding: 1rem 2rem;
  box-shadow: 0 1px 3px rgba(0,0,0,0.1);
  display: flex;
  justify-content: space-between;
  align-items: center;
}

.nav h1 {
  margin: 0;
  color: #2d5016;
}

.nav a {
  color: #2d5016;
  text-decoration: none;
  margin-left: 1rem;
  font-weight: 500;
}

.nav a:hover {
  text-decoration: underline;
}
</style>"#;

const VUE_APP_TAILWIND: &str = r#"<script setup>
import { RouterView } from 'vue-router'
</script>

<template>
  <div class="min-h-screen bg-gradient-to-br from-green-50 to-emerald-100">
    <nav class="bg-white shadow-sm">
      <div class="max-w-6xl mx-auto px-4 py-4 flex justify-between items-center">
        <h1 class="text-2xl font-bold text-green-700">🍃 Leaf</h1>
        <div class="space-x-4">
          <router-link to="/" class="text-green-600 hover:text-green-800 font-medium">Home</router-link>
        </div>
      </div>
    </nav>
    <RouterView />
  </div>
</template>"#;

const VUE_HOME: &str = r#"<template>
  <main class="container">
    <h1>Welcome to Leaf</h1>
    <p class="lead">A next-gen static site builder for designers and creatives</p>
    
    <div class="features">
      <div class="feature">
        <h3>⚡ Lightning Fast</h3>
        <p>Built with Rust for incredible performance</p>
      </div>
      <div class="feature">
        <h3>🎨 Beautiful</h3>
        <p>Visual editor and modern templates</p>
      </div>
      <div class="feature">
        <h3>🔥 Hot Reload</h3>
        <p>See changes instantly as you code</p>
      </div>
    </div>
  </main>
</template>

<style scoped>
.container {
  max-width: 1200px;
  margin: 0 auto;
  padding: 4rem 2rem;
}

.lead {
  font-size: 1.5rem;
  color: #666;
  text-align: center;
  margin-bottom: 3rem;
}

.features {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(300px, 1fr));
  gap: 2rem;
}

.feature {
  background: white;
  padding: 2rem;
  border-radius: 8px;
  box-shadow: 0 2px 8px rgba(0,0,0,0.1);
}
</style>"#;

const VUE_HOME_TAILWIND: &str = r#"<template>
  <main class="max-w-6xl mx-auto px-4 py-16">
    <div class="text-center mb-16">
      <h1 class="text-6xl font-bold text-gray-900 mb-4">
        Welcome to Leaf
      </h1>
      <p class="text-2xl text-gray-600">
        A next-gen static site builder for designers and creatives
      </p>
    </div>
    
    <div class="grid md:grid-cols-3 gap-8">
      <div class="bg-white rounded-xl p-8 shadow-lg hover:shadow-xl transition-shadow">
        <div class="text-4xl mb-4">⚡</div>
        <h3 class="text-2xl font-bold text-gray-900 mb-2">Lightning Fast</h3>
        <p class="text-gray-600">Built with Rust for incredible performance</p>
      </div>
      <div class="bg-white rounded-xl p-8 shadow-lg hover:shadow-xl transition-shadow">
        <div class="text-4xl mb-4">🎨</div>
        <h3 class="text-2xl font-bold text-gray-900 mb-2">Beautiful</h3>
        <p class="text-gray-600">Visual editor and modern templates</p>
      </div>
      <div class="bg-white rounded-xl p-8 shadow-lg hover:shadow-xl transition-shadow">
        <div class="text-4xl mb-4">🔥</div>
        <h3 class="text-2xl font-bold text-gray-900 mb-2">Hot Reload</h3>
        <p class="text-gray-600">See changes instantly as you code</p>
      </div>
    </div>
  </main>
</template>"#;

const SVELTE_VITE_CONFIG: &str = r#"import { defineConfig } from 'vite'
import { svelte } from '@sveltejs/vite-plugin-svelte'

export default defineConfig({
  plugins: [svelte()],
})"#;

const SVELTE_INDEX_HTML: &str = r#"<!DOCTYPE html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <link rel="icon" type="image/svg+xml" href="/vite.svg" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>Leaf Svelte App</title>
  </head>
  <body>
    <div id="app"></div>
    <script type="module" src="/src/main.js"></script>
  </body>
</html>"#;

const SVELTE_MAIN: &str = r#"import './app.css'
import App from './App.svelte'

const app = new App({
  target: document.getElementById('app'),
})

export default app"#;

const SVELTE_APP: &str = r#"<script>
  import { Router, Link, Route } from "svelte-routing";
  import Home from "./routes/Home.svelte";
</script>

<Router>
  <div class="app">
    <nav class="nav">
      <h1>🍃 Leaf</h1>
      <div>
        <Link to="/">Home</Link>
      </div>
    </nav>
    <Route path="/" component={Home} />
  </div>
</Router>

<style>
  :global(body) {
    margin: 0;
    font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif;
  }

  .app {
    min-height: 100vh;
    background: #fafafa;
  }

  .nav {
    background: white;
    padding: 1rem 2rem;
    box-shadow: 0 1px 3px rgba(0,0,0,0.1);
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  .nav h1 {
    margin: 0;
    color: #2d5016;
  }

  :global(.nav a) {
    color: #2d5016;
    text-decoration: none;
    margin-left: 1rem;
    font-weight: 500;
  }
</style>"#;

const SVELTE_APP_TAILWIND: &str = r#"<script>
  import { Router, Link, Route } from "svelte-routing";
  import Home from "./routes/Home.svelte";
</script>

<Router>
  <div class="min-h-screen bg-gradient-to-br from-green-50 to-emerald-100">
    <nav class="bg-white shadow-sm">
      <div class="max-w-6xl mx-auto px-4 py-4 flex justify-between items-center">
        <h1 class="text-2xl font-bold text-green-700">🍃 Leaf</h1>
        <div class="space-x-4">
          <Link to="/" class="text-green-600 hover:text-green-800 font-medium">Home</Link>
        </div>
      </div>
    </nav>
    <Route path="/" component={Home} />
  </div>
</Router>"#;

const SOLID_VITE_CONFIG: &str = r#"import { defineConfig } from 'vite'
import solid from 'vite-plugin-solid'

export default defineConfig({
  plugins: [solid()],
})"#;

const SOLID_INDEX_HTML: &str = r#"<!DOCTYPE html>
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1" />
    <title>Leaf Solid App</title>
  </head>
  <body>
    <noscript>You need to enable JavaScript to run this app.</noscript>
    <div id="root"></div>
    <script src="/src/index.tsx" type="module"></script>
  </body>
</html>"#;

const SOLID_MAIN: &str = r#"import { render } from 'solid-js/web'
import './index.css'
import App from './App'

const root = document.getElementById('root')

render(() => <App />, root!)"#;

const SOLID_APP: &str = r#"import { Component } from 'solid-js'
import { Router, Routes, Route, A } from '@solidjs/router'
import Home from './pages/Home'

const App: Component = () => {
  return (
    <Router>
      <div class="app">
        <nav class="nav">
          <h1>🍃 Leaf</h1>
          <div>
            <A href="/">Home</A>
          </div>
        </nav>
        <Routes>
          <Route path="/" component={Home} />
        </Routes>
      </div>
    </Router>
  )
}

export default App"#;

const SOLID_APP_TAILWIND: &str = r#"import { Component } from 'solid-js'
import { Router, Routes, Route, A } from '@solidjs/router'
import Home from './pages/Home'

const App: Component = () => {
  return (
    <Router>
      <div class="min-h-screen bg-gradient-to-br from-green-50 to-emerald-100">
        <nav class="bg-white shadow-sm">
          <div class="max-w-6xl mx-auto px-4 py-4 flex justify-between items-center">
            <h1 class="text-2xl font-bold text-green-700">🍃 Leaf</h1>
            <div class="space-x-4">
              <A href="/" class="text-green-600 hover:text-green-800 font-medium">Home</A>
            </div>
          </div>
        </nav>
        <Routes>
          <Route path="/" component={Home} />
        </Routes>
      </div>
    </Router>
  )
}

export default App"#;

const ASTRO_CONFIG: &str = r#"import { defineConfig } from 'astro/config';

export default defineConfig({
  // Configuration here
});"#;

const ASTRO_INDEX: &str = r#"---
import Layout from '../layouts/Layout.astro';
---

<Layout title="Welcome to Leaf">
  <main>
    <h1>Welcome to <span class="text-gradient">Leaf</span></h1>
    <p class="instructions">
      A next-gen static site builder for designers and creatives
    </p>
    <ul role="list" class="link-card-grid">
      <li class="link-card">
        <h2>⚡ Lightning Fast</h2>
        <p>Built with Rust for incredible performance</p>
      </li>
      <li class="link-card">
        <h2>🎨 Beautiful</h2>
        <p>Visual editor and modern templates</p>
      </li>
      <li class="link-card">
        <h2>🔥 Hot Reload</h2>
        <p>See changes instantly as you code</p>
      </li>
    </ul>
  </main>
</Layout>

<style>
  main {
    margin: auto;
    padding: 1rem;
    width: 800px;
    max-width: calc(100% - 2rem);
    color: white;
    font-size: 20px;
    line-height: 1.6;
  }
  h1 {
    font-size: 4rem;
    font-weight: 700;
    line-height: 1;
    text-align: center;
    margin-bottom: 1em;
  }
  .text-gradient {
    background-image: linear-gradient(45deg, #2d5016, #4a7c2a);
    -webkit-background-clip: text;
    -webkit-text-fill-color: transparent;
    background-size: 400%;
    background-position: 0%;
  }
  .instructions {
    margin-bottom: 2rem;
    text-align: center;
    color: #666;
  }
  .link-card-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(24ch, 1fr));
    gap: 2rem;
    padding: 0;
  }
  .link-card {
    list-style: none;
    background-color: white;
    padding: 1.5rem;
    border-radius: 8px;
    box-shadow: 0 2px 8px rgba(0,0,0,0.1);
  }
  .link-card h2 {
    margin: 0;
    font-size: 1.5rem;
    color: #2d5016;
  }
  .link-card p {
    margin-top: 0.5rem;
    color: #666;
  }
</style>"#;

const ASTRO_LAYOUT: &str = r#"---
interface Props {
  title: string;
}

const { title } = Astro.props;
---

<!doctype html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <meta name="description" content="Leaf - A next-gen static site builder" />
    <meta name="viewport" content="width=device-width" />
    <link rel="icon" type="image/svg+xml" href="/favicon.svg" />
    <meta name="generator" content={Astro.generator} />
    <title>{title}</title>
  </head>
  <body>
    <slot />
  </body>
</html>
<style is:global>
  * {
    box-sizing: border-box;
    margin: 0;
    padding: 0;
  }
  body {
    font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif;
    background: linear-gradient(to bottom right, #f0fdf4, #d1fae5);
    min-height: 100vh;
  }
</style>"#;

const TSCONFIG_ASTRO: &str = r#"{
  "extends": "astro/tsconfigs/strict",
  "compilerOptions": {
    "jsx": "react-jsx",
    "jsxImportSource": "react"
  }
}"#;

const VANILLA_VITE_CONFIG: &str = r#"import { defineConfig } from 'vite'

export default defineConfig({
  // Configuration here
})"#;

const VANILLA_INDEX_HTML: &str = r#"<!DOCTYPE html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <link rel="icon" type="image/svg+xml" href="/vite.svg" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>Leaf App</title>
  </head>
  <body>
    <div id="app">
      <nav class="nav">
        <h1>🍃 Leaf</h1>
      </nav>
      <main class="container">
        <h1>Welcome to Leaf</h1>
        <p class="lead">A next-gen static site builder for designers and creatives</p>
        
        <div class="features">
          <div class="feature">
            <h3>⚡ Lightning Fast</h3>
            <p>Built with Rust for incredible performance</p>
          </div>
          <div class="feature">
            <h3>🎨 Beautiful</h3>
            <p>Visual editor and modern templates</p>
          </div>
          <div class="feature">
            <h3>🔥 Hot Reload</h3>
            <p>See changes instantly as you code</p>
          </div>
        </div>
      </main>
    </div>
    <script type="module" src="/src/main.ts"></script>
  </body>
</html>"#;

const VANILLA_MAIN_TS: &str = r#"import './style.css'

console.log('Leaf app initialized!')

// Your code here"#;

const VANILLA_MAIN_JS: &str = r#"import './style.css'

console.log('Leaf app initialized!')

// Your code here"#;

const TSCONFIG_VANILLA: &str = r#"{
  "compilerOptions": {
    "target": "ES2020",
    "useDefineForClassFields": true,
    "module": "ESNext",
    "lib": ["ES2020", "DOM", "DOM.Iterable"],
    "skipLibCheck": true,
    "moduleResolution": "bundler",
    "allowImportingTsExtensions": true,
    "resolveJsonModule": true,
    "isolatedModules": true,
    "noEmit": true,
    "strict": true,
    "noUnusedLocals": true,
    "noUnusedParameters": true,
    "noFallthroughCasesInSwitch": true
  },
  "include": ["src"]
}"#;

const TAILWIND_CONFIG: &str = r#"/** @type {import('tailwindcss').Config} */
export default {
  content: [
    "./index.html",
    "./src/**/*.{js,ts,jsx,tsx,vue,svelte,astro}",
  ],
  theme: {
    extend: {},
  },
  plugins: [],
}"#;

const POSTCSS_CONFIG: &str = r#"export default {
  plugins: {
    tailwindcss: {},
    autoprefixer: {},
  },
}"#;

const TAILWIND_BASE_CSS: &str = r#"@tailwind base;
@tailwind components;
@tailwind utilities;"#;

const EDITOR_HTML: &str = r###"<!DOCTYPE html><html><head><meta charset="UTF-8"><title>Leaf Editor</title><style>*{margin:0;padding:0;box-sizing:border-box}body{font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',sans-serif;height:100vh;display:flex;flex-direction:column;background:#f8f9fa}.header{background:linear-gradient(135deg,#2d5016 0%,#4a7c2a 100%);color:white;padding:1rem 2rem}.header h1{font-size:1.5rem;font-weight:600}.container{display:flex;flex:1;overflow:hidden}.sidebar{width:280px;background:white;border-right:1px solid #e0e0e0;overflow-y:auto}.page-list{list-style:none}.page-item{padding:1rem 1.5rem;border-bottom:1px solid #f0f0f0;cursor:pointer;transition:background .2s}.page-item:hover{background:#f8f9fa}.page-item.active{background:#e8f5e9;border-left:3px solid #2d5016}.page-title{font-weight:600;color:#1a1a1a;margin-bottom:.25rem}.page-meta{font-size:.8rem;color:#666}.editor-pane{flex:1;display:flex;flex-direction:column;background:white}.editor-toolbar{padding:1rem 2rem;border-bottom:1px solid #e0e0e0;display:flex;gap:1rem;align-items:center;background:#fafafa}.btn{padding:.5rem 1rem;border:none;border-radius:6px;font-size:.9rem;font-weight:500;cursor:pointer;transition:all .2s}.btn-primary{background:#2d5016;color:white}.btn-primary:hover{background:#234010;transform:translateY(-1px)}.btn-secondary{background:white;color:#2d5016;border:1px solid #2d5016}.editor-content{flex:1;display:flex;overflow:hidden}.editor-area{flex:1;padding:2rem;overflow-y:auto}textarea{width:100%;height:100%;border:1px solid #e0e0e0;border-radius:8px;padding:1.5rem;font-family:'Monaco','Courier New',monospace;font-size:.95rem;line-height:1.6;resize:none;background:#fafafa}textarea:focus{outline:none;border-color:#2d5016}.preview-area{flex:1;padding:2rem;overflow-y:auto;border-left:1px solid #e0e0e0}.status{margin-left:auto;padding:.5rem 1rem;border-radius:6px;font-size:.85rem}.status.saved{background:#e8f5e9;color:#2d5016}.status.saving{background:#fff3e0;color:#e65100}.empty-state{display:flex;flex-direction:column;align-items:center;justify-content:center;height:100%;color:#666;text-align:center}</style></head><body><div class="header"><h1>Leaf Editor</h1></div><div class="container"><div class="sidebar"><ul class="page-list" id="pageList"></ul></div><div class="editor-pane"><div class="editor-toolbar"><button class="btn btn-primary" id="saveBtn">Save</button><button class="btn btn-secondary" id="previewBtn">Toggle Preview</button><div class="status" id="status"></div></div><div class="editor-content"><div class="editor-area" id="editorArea"><div class="empty-state"><h2>Select a page to edit</h2><p>Choose a page from the sidebar</p></div></div><div class="preview-area" id="previewArea" style="display:none"><div id="previewContent"></div></div></div></div></div><script>let pages=[],currentPage=null,showPreview=!1;async function loadPages(){const e=await fetch("/api/pages");pages=await e.json(),renderPageList()}function renderPageList(){document.getElementById("pageList").innerHTML=pages.map((e,t)=>{const n=currentPage&&currentPage.slug===e.slug;return`<li class="page-item ${n?"active":""}" onclick="selectPage(${t})"><div class="page-title">${e.frontmatter.title}</div><div class="page-meta">${e.frontmatter.date||"No date"}</div></li>`}).join("")}function selectPage(e){currentPage=pages[e],renderEditor(),renderPageList()}function renderEditor(){document.getElementById("editorArea").innerHTML=`<textarea id="editor">${currentPage.raw_markdown}</textarea>`,document.getElementById("editor").addEventListener("input",()=>{showPreview&&updatePreview()}),showPreview&&updatePreview()}function updatePreview(){const e=document.getElementById("editor").value;let t=e.split("\n---\n")[1]||e;t=t.replace(/^# (.*$)/gim,"<h1>$1</h1>").replace(/^## (.*$)/gim,"<h2>$1</h2>").replace(/\*\*(.*?)\*\*/gim,"<strong>$1</strong>").replace(/\n\n/g,"</p><p>"),document.getElementById("previewContent").innerHTML=t}async function savePage(){if(!currentPage)return;const e=document.getElementById("editor"),t=document.getElementById("status");t.className="status saving",t.textContent="Saving...";try{if(!(await fetch("/api/save",{method:"POST",headers:{"Content-Type":"application/json"},body:JSON.stringify({slug:currentPage.slug,content:e.value})})).ok)throw new Error("Save failed");t.className="status saved",t.textContent="Saved",setTimeout(()=>{t.textContent="",t.className="status"},2e3),await loadPages()}catch(e){t.className="status",t.textContent="Save failed",setTimeout(()=>{t.textContent=""},3e3)}}function togglePreview(){showPreview=!showPreview;const e=document.getElementById("previewArea");e.style.display=showPreview?"block":"none",showPreview&&currentPage&&updatePreview()}document.getElementById("saveBtn").addEventListener("click",savePage),document.getElementById("previewBtn").addEventListener("click",togglePreview),document.addEventListener("keydown",e=>{(e.metaKey||e.ctrlKey)&&"s"===e.key&&(e.preventDefault(),savePage()),(e.metaKey||e.ctrlKey)&&"p"===e.key&&(e.preventDefault(),togglePreview())}),loadPages()</script></body></html>"###;

fn init_vue_project(project_dir: &Path, typescript: bool, tailwind: bool) -> Result<()> {
    let ext = if typescript { "ts" } else { "js" };
    
    fs::create_dir_all(project_dir.join("src/components"))?;
    fs::create_dir_all(project_dir.join("src/views"))?;
    fs::create_dir_all(project_dir.join("public"))?;
    fs::create_dir_all(project_dir.join("content"))?;
    
    let package_json = format!("{{
  \"name\": \"{}\",
  \"private\": true,
  \"version\": \"0.1.0\",
  \"type\": \"module\",
  \"scripts\": {{
    \"dev\": \"vite\",
    \"build\": \"{}vite build\",
    \"preview\": \"vite preview\"
  }},
  \"dependencies\": {{
    \"vue\": \"^3.4.21\",
    \"vue-router\": \"^4.3.0\"{}
  }},
  \"devDependencies\": {{
    \"@vitejs/plugin-vue\": \"^5.0.4\",
    \"vite\": \"^5.2.0\"{}{}
  }}
}}",
        project_dir.file_name().unwrap().to_str().unwrap(),
        if typescript { "vue-tsc && " } else { "" },
        if tailwind { ",\"tailwindcss\": \"^3.4.1\"" } else { "" },
        if typescript { ",\"typescript\": \"^5.4.5\",\"vue-tsc\": \"^2.0.6\"" } else { "" },
        if tailwind { ",\"postcss\": \"^8.4.35\",\"autoprefixer\": \"^10.4.17\"" } else { "" }
    );
    fs::write(project_dir.join("package.json"), package_json)?;
    
    fs::write(project_dir.join(format!("vite.config.{}", ext)), VUE_VITE_CONFIG)?;
    
    if typescript {
        fs::write(project_dir.join("tsconfig.json"), TSCONFIG_VUE)?;
    }
    
    if tailwind {
        fs::write(project_dir.join("tailwind.config.js"), TAILWIND_CONFIG)?;
        fs::write(project_dir.join("postcss.config.js"), POSTCSS_CONFIG)?;
        fs::write(project_dir.join("src/style.css"), TAILWIND_BASE_CSS)?;
    } else {
        fs::write(project_dir.join("src/style.css"), DEFAULT_CSS)?;
    }
    
    fs::write(project_dir.join(format!("src/main.{}", ext)), 
        if tailwind { VUE_MAIN_TAILWIND } else { VUE_MAIN })?;
    fs::write(project_dir.join("src/App.vue"), 
        if tailwind { VUE_APP_TAILWIND } else { VUE_APP })?;
    fs::write(project_dir.join("src/views/Home.vue"), 
        if tailwind { VUE_HOME_TAILWIND } else { VUE_HOME })?;
    fs::write(project_dir.join("index.html"), VUE_INDEX_HTML)?;
    
    let config = SiteConfig {
        title: project_dir.file_name().unwrap().to_str().unwrap().to_string(),
        description: "A Vue site built with Leaf".to_string(),
        url: "https://example.com".to_string(),
        author: "Anonymous".to_string(),
        framework: Some("vue".to_string()),
        typescript,
        tailwind,
    };
    fs::write(project_dir.join("leaf.json"), serde_json::to_string_pretty(&config)?)?;
    fs::write(project_dir.join("content/hello.md"), DEFAULT_CONTENT)?;
    
    Ok(())
}

fn init_svelte_project(project_dir: &Path, typescript: bool, tailwind: bool) -> Result<()> {
    fs::create_dir_all(project_dir.join("src/lib"))?;
    fs::create_dir_all(project_dir.join("src/routes"))?;
    fs::create_dir_all(project_dir.join("static"))?;
    fs::create_dir_all(project_dir.join("content"))?;
    
    let package_json = format!("{{
  \"name\": \"{}\",
  \"private\": true,
  \"version\": \"0.1.0\",
  \"type\": \"module\",
  \"scripts\": {{
    \"dev\": \"vite\",
    \"build\": \"vite build\",
    \"preview\": \"vite preview\"
  }},
  \"dependencies\": {{
    \"svelte\": \"^4.2.12\",
    \"svelte-routing\": \"^2.12.0\"{}
  }},
  \"devDependencies\": {{
    \"@sveltejs/vite-plugin-svelte\": \"^3.0.2\",
    \"vite\": \"^5.2.0\"{}{}
  }}
}}",
        project_dir.file_name().unwrap().to_str().unwrap(),
        if tailwind { ",\"tailwindcss\": \"^3.4.1\"" } else { "" },
        if typescript { ",\"typescript\": \"^5.4.5\",\"svelte-check\": \"^3.6.7\"" } else { "" },
        if tailwind { ",\"postcss\": \"^8.4.35\",\"autoprefixer\": \"^10.4.17\"" } else { "" }
    );
    fs::write(project_dir.join("package.json"), package_json)?;
    
    fs::write(project_dir.join("vite.config.js"), SVELTE_VITE_CONFIG)?;
    
    if tailwind {
        fs::write(project_dir.join("tailwind.config.js"), TAILWIND_CONFIG)?;
        fs::write(project_dir.join("postcss.config.js"), POSTCSS_CONFIG)?;
        fs::write(project_dir.join("src/app.css"), TAILWIND_BASE_CSS)?;
    } else {
        fs::write(project_dir.join("src/app.css"), DEFAULT_CSS)?;
    }
    
    fs::write(project_dir.join("src/main.js"), SVELTE_MAIN)?;
    fs::write(project_dir.join("src/App.svelte"), 
        if tailwind { SVELTE_APP_TAILWIND } else { SVELTE_APP })?;
    fs::write(project_dir.join("index.html"), SVELTE_INDEX_HTML)?;
    
    let config = SiteConfig {
        title: project_dir.file_name().unwrap().to_str().unwrap().to_string(),
        description: "A Svelte site built with Leaf".to_string(),
        url: "https://example.com".to_string(),
        author: "Anonymous".to_string(),
        framework: Some("svelte".to_string()),
        typescript,
        tailwind,
    };
    fs::write(project_dir.join("leaf.json"), serde_json::to_string_pretty(&config)?)?;
    fs::write(project_dir.join("content/hello.md"), DEFAULT_CONTENT)?;
    
    Ok(())
}

fn init_solid_project(project_dir: &Path, typescript: bool, tailwind: bool) -> Result<()> {
    fs::create_dir_all(project_dir.join("src/components"))?;
    fs::create_dir_all(project_dir.join("src/pages"))?;
    fs::create_dir_all(project_dir.join("public"))?;
    fs::create_dir_all(project_dir.join("content"))?;
    
    let ext = if typescript { "tsx" } else { "jsx" };
    
    let package_json = format!("{{
  \"name\": \"{}\",
  \"version\": \"0.1.0\",
  \"type\": \"module\",
  \"scripts\": {{
    \"dev\": \"vite\",
    \"build\": \"vite build\",
    \"preview\": \"vite preview\"
  }},
  \"dependencies\": {{
    \"solid-js\": \"^1.8.15\",
    \"@solidjs/router\": \"^0.13.0\"{}
  }},
  \"devDependencies\": {{
    \"vite\": \"^5.2.0\",
    \"vite-plugin-solid\": \"^2.10.2\"{}{}
  }}
}}",
        project_dir.file_name().unwrap().to_str().unwrap(),
        if tailwind { ",\"tailwindcss\": \"^3.4.1\"" } else { "" },
        if typescript { ",\"typescript\": \"^5.4.5\"" } else { "" },
        if tailwind { ",\"postcss\": \"^8.4.35\",\"autoprefixer\": \"^10.4.17\"" } else { "" }
    );
    fs::write(project_dir.join("package.json"), package_json)?;
    
    fs::write(project_dir.join(format!("vite.config.{}", if typescript { "ts" } else { "js" })), SOLID_VITE_CONFIG)?;
    
    if typescript {
        fs::write(project_dir.join("tsconfig.json"), TSCONFIG_REACT)?;
    }
    
    if tailwind {
        fs::write(project_dir.join("tailwind.config.js"), TAILWIND_CONFIG)?;
        fs::write(project_dir.join("postcss.config.js"), POSTCSS_CONFIG)?;
        fs::write(project_dir.join("src/index.css"), TAILWIND_BASE_CSS)?;
    } else {
        fs::write(project_dir.join("src/index.css"), DEFAULT_CSS)?;
    }
    
    fs::write(project_dir.join(format!("src/index.{}", ext)), SOLID_MAIN)?;
    fs::write(project_dir.join(format!("src/App.{}", ext)), 
        if tailwind { SOLID_APP_TAILWIND } else { SOLID_APP })?;
    fs::write(project_dir.join("index.html"), SOLID_INDEX_HTML)?;
    
    let config = SiteConfig {
        title: project_dir.file_name().unwrap().to_str().unwrap().to_string(),
        description: "A SolidJS site built with Leaf".to_string(),
        url: "https://example.com".to_string(),
        author: "Anonymous".to_string(),
        framework: Some("solid".to_string()),
        typescript,
        tailwind,
    };
    fs::write(project_dir.join("leaf.json"), serde_json::to_string_pretty(&config)?)?;
    fs::write(project_dir.join("content/hello.md"), DEFAULT_CONTENT)?;
    
    Ok(())
}

fn init_astro_project(project_dir: &Path, typescript: bool, tailwind: bool) -> Result<()> {
    fs::create_dir_all(project_dir.join("src/pages"))?;
    fs::create_dir_all(project_dir.join("src/layouts"))?;
    fs::create_dir_all(project_dir.join("src/components"))?;
    fs::create_dir_all(project_dir.join("public"))?;
    fs::create_dir_all(project_dir.join("content"))?;
    
    let package_json = format!("{{
  \"name\": \"{}\",
  \"type\": \"module\",
  \"version\": \"0.1.0\",
  \"scripts\": {{
    \"dev\": \"astro dev\",
    \"build\": \"astro build\",
    \"preview\": \"astro preview\"
  }},
  \"dependencies\": {{
    \"astro\": \"^4.5.0\"{}
  }},
  \"devDependencies\": {{{}
  }}
}}",
        project_dir.file_name().unwrap().to_str().unwrap(),
        if tailwind { ",\"@astrojs/tailwind\": \"^5.1.0\",\"tailwindcss\": \"^3.4.1\"" } else { "" },
        if typescript { "\"typescript\": \"^5.4.5\"" } else { "" }
    );
    fs::write(project_dir.join("package.json"), package_json)?;
    
    fs::write(project_dir.join("astro.config.mjs"), ASTRO_CONFIG)?;
    fs::write(project_dir.join("src/pages/index.astro"), ASTRO_INDEX)?;
    fs::write(project_dir.join("src/layouts/Layout.astro"), ASTRO_LAYOUT)?;
    
    if typescript {
        fs::write(project_dir.join("tsconfig.json"), TSCONFIG_ASTRO)?;
    }
    
    let config = SiteConfig {
        title: project_dir.file_name().unwrap().to_str().unwrap().to_string(),
        description: "An Astro site built with Leaf".to_string(),
        url: "https://example.com".to_string(),
        author: "Anonymous".to_string(),
        framework: Some("astro".to_string()),
        typescript,
        tailwind,
    };
    fs::write(project_dir.join("leaf.json"), serde_json::to_string_pretty(&config)?)?;
    fs::write(project_dir.join("content/hello.md"), DEFAULT_CONTENT)?;
    
    Ok(())
}
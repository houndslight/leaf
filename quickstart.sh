#!/bin/bash

# Leaf Quickstart Script
# Interactive site generator for Leaf

set -e

# Colors for output
GREEN='\033[0;32m'
BLUE='\033[0;34m'
YELLOW='\033[1;33m'
NC='\033[0m' # No Color

echo -e "${GREEN}"
echo "╔═══════════════════════════════════════╗"
echo "║     Leaf Site Generator v1.0          ║"
echo "║  Lightning-fast static sites          ║"
echo "╚═══════════════════════════════════════╝"
echo -e "${NC}"

# Check if leaf is installed
if ! command -v leaf &> /dev/null; then
    echo -e "${YELLOW}Leaf is not installed. Installing now...${NC}"
    cargo install --path .
fi

# Prompt for site information
echo -e "${BLUE}Let's create your site!${NC}\n"

read -p "What type of site do you want? (portfolio/blog/docs/landing): " site_type
site_type=${site_type:-portfolio}

read -p "Project name (e.g., my-awesome-site): " project_name
if [ -z "$project_name" ]; then
    echo -e "${YELLOW}Using default: my-site${NC}"
    project_name="my-site"
fi

read -p "Site title: " site_title
site_title=${site_title:-"My Site"}

read -p "Site description: " site_description
site_description=${site_description:-"A beautiful site built with Leaf"}

read -p "Your name: " author_name
author_name=${author_name:-"Anonymous"}

read -p "Site URL (e.g., https://mysite.com): " site_url
site_url=${site_url:-"https://example.com"}

echo -e "\n${GREEN}Creating your $site_type site...${NC}\n"

# Create the project
leaf new "$project_name"
cd "$project_name"

# Update leaf.json with user's info
cat > leaf.json << EOF
{
  "title": "$site_title",
  "description": "$site_description",
  "url": "$site_url",
  "author": "$author_name"
}
EOF

# Create content based on site type
case $site_type in
    portfolio)
        echo -e "${BLUE}Setting up portfolio site...${NC}"
        
        # About page
        cat > content/about.md << 'EOF'
---
{
  "title": "About Me",
  "layout": "page"
}
---

# About Me

Welcome! I'm a creative professional passionate about design and technology.

## What I Do

- User Interface Design
- User Experience Research
- Frontend Development
- Creative Direction

## Get in Touch

Feel free to reach out if you'd like to collaborate!
EOF

        # Projects page
        cat > content/projects.md << 'EOF'
---
{
  "title": "Projects",
  "layout": "page"
}
---

# My Projects

## Project One

A stunning web application that showcases modern design principles.

**Technologies:** React, TypeScript, Tailwind CSS

## Project Two

An innovative mobile experience focused on user delight.

**Technologies:** React Native, Node.js, PostgreSQL

## Project Three

A comprehensive design system used across multiple products.

**Technologies:** Figma, Storybook, Design Tokens
EOF

        # Contact page
        cat > content/contact.md << 'EOF'
---
{
  "title": "Contact",
  "layout": "page"
}
---

# Get in Touch

I'd love to hear from you! Whether it's a project inquiry, collaboration opportunity, or just to say hello.

**Email:** hello@example.com
**Twitter:** @yourhandle
**LinkedIn:** linkedin.com/in/yourprofile

Let's create something amazing together!
EOF
        ;;
        
    blog)
        echo -e "${BLUE}Setting up blog site...${NC}"
        
        cat > content/getting-started.md << 'EOF'
---
{
  "title": "Getting Started with Blogging",
  "date": "2025-01-15",
  "author": "Blog Author",
  "tags": ["writing", "blogging"],
  "description": "My first blog post"
}
---

# Getting Started with Blogging

Welcome to my blog! This is where I'll share my thoughts, experiences, and insights.

## Why I'm Blogging

Writing helps me organize my thoughts and share knowledge with others. I'm excited to document my journey.

## What to Expect

- Regular updates on my projects
- Tutorials and how-tos
- Personal reflections
- Industry insights

Stay tuned for more content!
EOF

        cat > content/5-design-tips.md << 'EOF'
---
{
  "title": "5 Design Tips for Beginners",
  "date": "2025-01-14",
  "author": "Blog Author",
  "tags": ["design", "tips"],
  "description": "Essential design principles"
}
---

# 5 Design Tips for Beginners

If you're just starting out in design, these tips will help you create better work.

## 1. Less is More

Simplicity often leads to better design. Remove unnecessary elements.

## 2. Consistency Matters

Use consistent spacing, colors, and typography throughout your design.

## 3. White Space is Your Friend

Don't be afraid of empty space. It helps content breathe.

## 4. Typography is Key

Choose fonts carefully and limit yourself to 2-3 typefaces maximum.

## 5. Get Feedback Early

Share your work and iterate based on feedback.

Happy designing!
EOF
        ;;
        
    docs)
        echo -e "${BLUE}Setting up documentation site...${NC}"
        
        cat > content/introduction.md << 'EOF'
---
{
  "title": "Introduction",
  "layout": "page"
}
---

# Introduction

Welcome to the documentation! This guide will help you get started quickly.

## Overview

This documentation covers everything you need to know about using our product effectively.

## Quick Start

Follow these steps to get up and running:

1. Install the required dependencies
2. Configure your environment
3. Run the application
4. Explore the features

## Need Help?

If you run into any issues, check our FAQ or reach out to support.
EOF

        cat > content/installation.md << 'EOF'
---
{
  "title": "Installation Guide",
  "layout": "page"
}
---

# Installation Guide

## Prerequisites

Before you begin, ensure you have:

- Node.js 18+ installed
- npm or yarn package manager
- Git for version control

## Installation Steps

### Step 1: Clone the Repository

```bash
git clone https://github.com/yourusername/yourproject.git
cd yourproject
```

### Step 2: Install Dependencies

```bash
npm install
```

### Step 3: Configure Environment

Create a `.env` file in the root directory:

```
API_KEY=your_api_key_here
DATABASE_URL=your_database_url
```

### Step 4: Run the Application

```bash
npm run dev
```

Your application should now be running at `http://localhost:3000`!
EOF

        cat > content/api-reference.md << 'EOF'
---
{
  "title": "API Reference",
  "layout": "page"
}
---

# API Reference

Complete reference for all API endpoints.

## Authentication

All API requests require authentication using an API key.

```bash
curl -H "Authorization: Bearer YOUR_API_KEY" \
  https://api.example.com/endpoint
```

## Endpoints

### GET /users

Retrieve a list of users.

**Parameters:**
- `page` (optional): Page number
- `limit` (optional): Results per page

**Response:**
```json
{
  "users": [],
  "total": 100,
  "page": 1
}
```

### POST /users

Create a new user.

**Body:**
```json
{
  "name": "John Doe",
  "email": "john@example.com"
}
```
EOF
        ;;
        
    landing)
        echo -e "${BLUE}Setting up landing page site...${NC}"
        
        cat > content/home.md << 'EOF'
---
{
  "title": "Welcome",
  "layout": "page"
}
---

# Transform Your Ideas Into Reality

We help businesses create stunning digital experiences that users love.

## Why Choose Us

**Fast & Reliable**
Lightning-fast performance that scales with your business.

**Beautiful Design**
Pixel-perfect interfaces that delight your users.

**Easy to Use**
Intuitive workflows that save you time and effort.

## Ready to Get Started?

Join thousands of satisfied customers and transform your business today.

[Get Started Now](#contact)
EOF

        cat > content/features.md << 'EOF'
---
{
  "title": "Features",
  "layout": "page"
}
---

# Powerful Features

Everything you need to succeed, all in one place.

## Lightning Fast

Optimized for performance, your site loads in milliseconds.

## Fully Responsive

Perfect on desktop, tablet, and mobile devices.

## SEO Optimized

Built with best practices to help you rank higher.

## Easy Customization

No coding required. Customize everything with our visual editor.

## 24/7 Support

Our team is always here to help you succeed.

## Analytics Included

Track your performance with built-in analytics.
EOF

        cat > content/pricing.md << 'EOF'
---
{
  "title": "Pricing",
  "layout": "page"
}
---

# Simple, Transparent Pricing

Choose the plan that's right for you.

## Starter - $9/month

Perfect for personal projects and small sites.

- 5 pages
- 1GB storage
- Basic support
- SSL included

## Professional - $29/month

Great for growing businesses.

- Unlimited pages
- 10GB storage
- Priority support
- SSL included
- Custom domain

## Enterprise - Custom

For large organizations with specific needs.

- Everything in Professional
- Dedicated support
- Custom integrations
- SLA guarantee

[Contact us for pricing](#contact)
EOF
        ;;
esac

# Create enhanced templates based on site type
mkdir -p templates

cat > templates/index.html << 'EOF'
<!DOCTYPE html>
<html lang="en">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <title>{{ site.title }}</title>
    <meta name="description" content="{{ site.description }}">
    <link rel="stylesheet" href="/style.css">
</head>
<body>
    <nav class="navbar">
        <div class="container">
            <h1 class="logo">{{ site.title }}</h1>
            <ul class="nav-links">
                {% for page in pages %}
                <li><a href="{{ page.url }}">{{ page.frontmatter.title }}</a></li>
                {% endfor %}
            </ul>
        </div>
    </nav>
    
    <header class="hero">
        <div class="container">
            <h1>{{ site.title }}</h1>
            <p class="subtitle">{{ site.description }}</p>
        </div>
    </header>
    
    <main class="container">
        <section class="pages-grid">
            {% for page in pages %}
            <article class="page-card">
                <h2><a href="{{ page.url }}">{{ page.frontmatter.title }}</a></h2>
                {% if page.frontmatter.description %}
                <p>{{ page.frontmatter.description }}</p>
                {% endif %}
                {% if page.frontmatter.date %}
                <time>{{ page.frontmatter.date }}</time>
                {% endif %}
            </article>
            {% endfor %}
        </section>
    </main>
    
    <footer>
        <div class="container">
            <p>&copy; 2025 {{ site.author }}. Built with Leaf.</p>
        </div>
    </footer>
</body>
</html>
EOF

cat > templates/page.html << 'EOF'
<!DOCTYPE html>
<html lang="en">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <title>{{ page.frontmatter.title }} - {{ site.title }}</title>
    <meta name="description" content="{{ page.frontmatter.description }}">
    <link rel="stylesheet" href="/style.css">
</head>
<body>
    <nav class="navbar">
        <div class="container">
            <a href="/" class="logo">{{ site.title }}</a>
        </div>
    </nav>
    
    <main class="container">
        <article class="content-page">
            <header>
                <h1>{{ page.frontmatter.title }}</h1>
                {% if page.frontmatter.date %}
                <time>{{ page.frontmatter.date }}</time>
                {% endif %}
                {% if page.frontmatter.author %}
                <span class="author">by {{ page.frontmatter.author }}</span>
                {% endif %}
            </header>
            
            <div class="content">
                {{ page.content | safe }}
            </div>
            
            {% if page.frontmatter.tags %}
            <div class="tags">
                {% for tag in page.frontmatter.tags %}
                <span class="tag">{{ tag }}</span>
                {% endfor %}
            </div>
            {% endif %}
        </article>
    </main>
    
    <footer>
        <div class="container">
            <p>&copy; 2025 {{ site.author }}. Built with Leaf.</p>
        </div>
    </footer>
</body>
</html>
EOF

# Enhanced CSS
cat > static/style.css << 'EOF'
* {
  margin: 0;
  padding: 0;
  box-sizing: border-box;
}

:root {
  --primary: #2d5016;
  --primary-dark: #1a3009;
  --text: #1a1a1a;
  --text-light: #666;
  --bg: #ffffff;
  --bg-alt: #f8f9fa;
  --border: #e0e0e0;
  --shadow: rgba(0, 0, 0, 0.1);
}

body {
  font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', 'Roboto', sans-serif;
  line-height: 1.6;
  color: var(--text);
  background: var(--bg-alt);
}

.container {
  max-width: 1200px;
  margin: 0 auto;
  padding: 0 2rem;
}

/* Navigation */
.navbar {
  background: var(--bg);
  border-bottom: 1px solid var(--border);
  padding: 1rem 0;
  position: sticky;
  top: 0;
  z-index: 100;
}

.navbar .container {
  display: flex;
  justify-content: space-between;
  align-items: center;
}

.logo {
  font-size: 1.5rem;
  font-weight: 600;
  color: var(--primary);
  text-decoration: none;
}

.nav-links {
  display: flex;
  list-style: none;
  gap: 2rem;
}

.nav-links a {
  color: var(--text);
  text-decoration: none;
  font-weight: 500;
  transition: color 0.2s;
}

.nav-links a:hover {
  color: var(--primary);
}

/* Hero */
.hero {
  background: linear-gradient(135deg, var(--primary) 0%, var(--primary-dark) 100%);
  color: white;
  padding: 6rem 0;
  text-align: center;
}

.hero h1 {
  font-size: 3rem;
  font-weight: 700;
  margin-bottom: 1rem;
}

.subtitle {
  font-size: 1.25rem;
  opacity: 0.9;
}

/* Main Content */
main {
  padding: 4rem 0;
}

.pages-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(300px, 1fr));
  gap: 2rem;
  margin-top: 2rem;
}

.page-card {
  background: var(--bg);
  padding: 2rem;
  border-radius: 8px;
  box-shadow: 0 2px 8px var(--shadow);
  transition: transform 0.2s, box-shadow 0.2s;
}

.page-card:hover {
  transform: translateY(-4px);
  box-shadow: 0 4px 16px var(--shadow);
}

.page-card h2 {
  margin-bottom: 0.5rem;
}

.page-card a {
  color: var(--primary);
  text-decoration: none;
}

.page-card a:hover {
  text-decoration: underline;
}

.page-card time {
  color: var(--text-light);
  font-size: 0.875rem;
}

/* Content Page */
.content-page {
  background: var(--bg);
  padding: 3rem;
  border-radius: 8px;
  box-shadow: 0 2px 8px var(--shadow);
  max-width: 800px;
  margin: 0 auto;
}

.content-page header {
  margin-bottom: 2rem;
  padding-bottom: 1rem;
  border-bottom: 2px solid var(--border);
}

.content-page h1 {
  color: var(--primary);
  margin-bottom: 0.5rem;
}

.content-page time,
.content-page .author {
  color: var(--text-light);
  font-size: 0.875rem;
  margin-right: 1rem;
}

.content h2 {
  margin-top: 2rem;
  margin-bottom: 1rem;
  color: var(--primary-dark);
}

.content h3 {
  margin-top: 1.5rem;
  margin-bottom: 0.75rem;
}

.content p {
  margin-bottom: 1rem;
}

.content ul,
.content ol {
  margin-bottom: 1rem;
  padding-left: 2rem;
}

.content li {
  margin-bottom: 0.5rem;
}

.content a {
  color: var(--primary);
  text-decoration: none;
}

.content a:hover {
  text-decoration: underline;
}

.content img {
  max-width: 100%;
  height: auto;
  border-radius: 4px;
  margin: 1.5rem 0;
}

.content code {
  background: var(--bg-alt);
  padding: 0.2rem 0.4rem;
  border-radius: 3px;
  font-family: 'Monaco', 'Courier New', monospace;
  font-size: 0.9em;
  color: var(--primary-dark);
}

.content pre {
  background: #1a1a1a;
  color: #f5f5f5;
  padding: 1.5rem;
  border-radius: 8px;
  overflow-x: auto;
  margin: 1.5rem 0;
}

.content pre code {
  background: none;
  padding: 0;
  color: inherit;
}

.content blockquote {
  border-left: 4px solid var(--primary);
  padding-left: 1.5rem;
  margin: 1.5rem 0;
  font-style: italic;
  color: var(--text-light);
}

/* Tags */
.tags {
  display: flex;
  gap: 0.5rem;
  margin-top: 2rem;
  padding-top: 1rem;
  border-top: 1px solid var(--border);
}

.tag {
  background: var(--bg-alt);
  padding: 0.25rem 0.75rem;
  border-radius: 16px;
  font-size: 0.875rem;
  color: var(--primary);
  border: 1px solid var(--primary);
}

/* Footer */
footer {
  background: var(--primary-dark);
  color: white;
  padding: 2rem 0;
  margin-top: 4rem;
  text-align: center;
}

/* Responsive */
@media (max-width: 768px) {
  .hero h1 {
    font-size: 2rem;
  }
  
  .subtitle {
    font-size: 1rem;
  }
  
  .nav-links {
    gap: 1rem;
  }
  
  .pages-grid {
    grid-template-columns: 1fr;
  }
  
  .content-page {
    padding: 1.5rem;
  }
}
EOF

echo -e "\n${GREEN}Success! Your $site_type site is ready!${NC}\n"
echo -e "${BLUE}Quick commands:${NC}"
echo -e "  ${YELLOW}leaf dev${NC}              - Start dev server"
echo -e "  ${YELLOW}leaf build${NC}            - Build for production"
echo -e "  ${YELLOW}leaf create page <name>${NC} - Create new page"
echo -e "\n${GREEN}Next steps:${NC}"
echo -e "  1. Run: ${YELLOW}leaf dev${NC}"
echo -e "  2. Open: ${YELLOW}http://localhost:3000${NC}"
echo -e "  3. Edit: ${YELLOW}http://localhost:3000/editor${NC}"
echo -e "\n${BLUE}Happy building!${NC}"
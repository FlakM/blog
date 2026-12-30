#!/usr/bin/env python3
"""
Browser-based E2E tests for the blog application.

This module provides comprehensive browser automation testing for:
- Like button functionality and UI interactions
- JavaScript behavior and error handling
- Real user workflows and journeys
- Cross-browser compatibility testing
"""

import asyncio
import json
import time
import sys
from termcolor import cprint
from playwright.async_api import async_playwright, Page, Browser


class BlogE2ETests:
    """Browser-based end-to-end tests for the blog application..."""
    
    def __init__(self, base_url="http://server", screenshots_dir="/tmp/playwright-screenshots"):
        self.base_url = base_url
        self.browser = None
        self.context = None
        self.page = None
        self.post_slug = "automate_boring_stuff"
        self.screenshots_dir = screenshots_dir
        self.screenshot_counter = 0
        
        # Create screenshots directory
        import os
        os.makedirs(self.screenshots_dir, exist_ok=True)
    
    async def setup_browser(self, headless=True):
        """Initialize browser for testing."""
        cprint("Setting up browser for E2E testing...", "yellow")
        
        self.playwright = await async_playwright().start()
        self.browser = await self.playwright.chromium.launch(
            headless=headless,
            args=[
                '--no-sandbox',
                '--disable-dev-shm-usage',
                '--disable-gpu',
                '--disable-web-security',
                '--disable-features=VizDisplayCompositor'
            ]
        )
        
        self.context = await self.browser.new_context(
            viewport={'width': 1280, 'height': 720}
        )
        self.page = await self.context.new_page()
        
        # Enable console logging for debugging
        self.page.on("console", lambda msg: cprint(f"Browser Console: {msg.text}", "cyan"))
        self.page.on("pageerror", lambda exc: cprint(f"Browser Error: {exc}", "red"))
    
    async def take_screenshot(self, name):
        """Take a screenshot with a descriptive name."""
        if self.page:
            self.screenshot_counter += 1
            filename = f"{self.screenshot_counter:02d}_{name}.png"
            filepath = f"{self.screenshots_dir}/{filename}"
            await self.page.screenshot(path=filepath, full_page=True)
            cprint(f"📸 Screenshot saved: {filepath}", "blue")
    
    async def teardown_browser(self):
        """Clean up browser resources."""
        if self.page:
            await self.page.close()
        if self.context:
            await self.context.close()
        if self.browser:
            await self.browser.close()
        if hasattr(self, 'playwright'):
            await self.playwright.stop()
    
    async def test_blog_page_loads(self):
        """Test that the blog post page loads correctly."""
        cprint("Testing blog page loads...", "blue")
        
        url = f"{self.base_url}/posts/automate_boring_stuff"
        await self.page.goto(url)
        
        # Take screenshot after navigation
        await self.take_screenshot("page_loaded")
        
        # Wait for the page to fully load
        await self.page.wait_for_load_state("networkidle")
        
        # Verify page title
        title = await self.page.title()
        assert "Automating the pain away" in title, f"Expected page title to contain 'Automating the pain away', got: {title}"
        
        # Verify main heading
        heading = await self.page.locator("h1").text_content()
        assert "Automating the pain away" in heading, f"Expected heading to contain 'Automating the pain away', got: {heading}"
        
        await self.reaction("heart").wait_for(state="visible")
        
        cprint("✓ Blog page loads correctly", "green")
    
    async def open_post(self):
        await self.page.goto(f"{self.base_url}/posts/{self.post_slug}")
        await self.page.wait_for_load_state("networkidle")

    def reaction(self, key):
        return self.page.locator(f'#like-section-{self.post_slug} [data-react="{key}"]')

    async def reaction_count(self, key):
        return int(await self.reaction(key).locator("[data-count]").text_content())

    async def test_reaction_counts_load(self):
        """Test that reaction counts match the API."""
        cprint("Testing reaction counts load...", "blue")

        async with self.page.expect_response(f"**/api/likes/{self.post_slug}") as info:
            await self.page.goto(f"{self.base_url}/posts/{self.post_slug}")
        response = await info.value
        data = await response.json()
        await self.page.wait_for_load_state("networkidle")
        assert await self.reaction_count("heart") == data["reactions"].get("heart", 0)

        cprint("✓ Reaction counts load correctly", "green")

    async def test_smashing_reactions(self):
        """Test that repeated clicks are batched, counted and persisted."""
        cprint("Testing reaction smashing...", "blue")

        await self.open_post()
        before = await self.reaction_count("crab")
        async with self.page.expect_response(f"**/api/like/{self.post_slug}") as info:
            for _ in range(5):
                await self.reaction("crab").dispatch_event("click")
        response = await info.value
        data = await response.json()
        assert data["success"], data
        assert data["reactions"]["crab"] == before + 5, data
        await self.take_screenshot("reactions_smashed")

        await self.open_post()
        assert await self.reaction_count("crab") == before + 5, "reactions did not persist"

        cprint("✓ Repeated reactions are counted and persisted", "green")

    async def test_javascript_error_handling(self):
        """Test the message shown when the backend is unavailable."""
        cprint("Testing JavaScript error handling...", "blue")

        await self.open_post()
        pattern = "**/api/like/**"
        await self.page.route(pattern, lambda route: route.abort())
        try:
            await self.reaction("heart").dispatch_event("click")
            message = self.page.locator(f"#like-section-{self.post_slug} [data-like-message]")
            await message.wait_for(state="visible", timeout=10000)
            assert "Could not save" in await message.text_content()
            await self.take_screenshot("error_message_displayed")
        finally:
            await self.page.unroute(pattern)

        cprint("✓ JavaScript error handling works", "green")

    async def test_subscribe(self):
        """Test that signing up confirms and hides the other signup spots."""
        cprint("Testing email signup...", "blue")

        await self.open_post()
        card = self.page.locator("#subscribe")
        await card.locator('input[name="email"]').fill("reader@example.com")
        async with self.page.expect_response("**/api/subscribe") as info:
            await card.locator('button[type="submit"]').click()
        response = await info.value
        assert response.status == 204, response.status
        await card.get_by_text("you're on the list").wait_for(state="visible")
        events = await self.page.evaluate("(window.plausible.q || []).map((call) => call[0])")
        assert "Subscribe" in events, events
        assert await self.page.locator("[data-subscribe-rail]").is_hidden()
        assert await self.page.locator("[data-subscribe-link]").is_hidden()

        cprint("✓ Email signup works", "green")

    async def test_image_lightbox(self):
        """Test that images open over the post and every way out returns to it."""
        cprint("Testing image lightbox...", "blue")

        url = f"{self.base_url}/posts/heap_allocation/"
        await self.page.goto(url)
        await self.page.wait_for_load_state("networkidle")
        link = self.page.locator("a[data-lightbox]").first
        dialog = self.page.locator("dialog.lightbox")
        await self.page.evaluate("addEventListener('click', () => window.clickedAt = scrollY, true)")

        async def click_x():
            await dialog.get_by_role("button", name="Close image").click()

        async def click_backdrop():
            await self.page.mouse.click(5, 400)

        closers = {
            "X": click_x,
            "Escape": lambda: self.page.keyboard.press("Escape"),
            "backdrop": click_backdrop,
            "Back": lambda: self.page.evaluate("history.back()"),
        }
        for name, close in closers.items():
            await link.click()
            before = await self.page.evaluate("clickedAt")
            await dialog.wait_for(state="visible")
            assert self.page.url == url, (name, self.page.url)
            await close()
            await dialog.wait_for(state="hidden")
            await self.page.wait_for_function("!history.state?.lightbox")
            assert self.page.url == url, (name, self.page.url)
            assert abs(await self.page.evaluate("scrollY") - before) <= 1, name
            assert await link.evaluate("(element) => element === document.activeElement"), name

        cprint("✓ Image lightbox works", "green")

    async def test_fediverse_replies_render_as_thread(self):
        """Test that public Fediverse replies render as a nested thread."""
        cprint("Testing Fediverse reply rendering...", "blue")

        root_id = "https://social.example/users/alice/statuses/1"
        child_id = "https://social.example/users/bob/statuses/2"
        payload = {
            "links": [],
            "replies": 2,
            "boosts": 1,
            "reply_items": [
                {
                    "id": root_id,
                    "url": root_id,
                    "in_reply_to": None,
                    "author": "@alice@social.example",
                    "author_name": "Alice Example",
                    "author_url": "https://social.example/@alice",
                    "avatar_url": "https://social.example/avatars/alice.png",
                    "content": '<p>Root reply with <a href="https://example.com">a link</a> :blobcat:</p>',
                    "summary": "Networking",
                    "language": "pl",
                    "emojis": {":blobcat:": "https://social.example/blobcat.png"},
                    "attachments": [{"type": "Document", "mediaType": "image/png", "name": "A router"}],
                    "published_at": "2026-08-25T10:00:00Z",
                    "updated_at": None,
                },
                {
                    "id": child_id,
                    "url": child_id,
                    "in_reply_to": root_id,
                    "author": "@bob@social.example",
                    "author_name": "Bob Example",
                    "author_url": "https://social.example/@bob",
                    "avatar_url": None,
                    "content": "<p>Nested edited reply</p>",
                    "published_at": "2026-08-25T10:05:00Z",
                    "updated_at": "2026-08-25T10:06:00Z",
                },
            ],
        }

        async def fulfill_discussion(route):
            await route.fulfill(json=payload)

        pattern = "**/api/discussions/automate_boring_stuff"
        await self.page.route(pattern, fulfill_discussion)
        try:
            await self.page.goto(f"{self.base_url}/posts/automate_boring_stuff")
            section = self.page.locator("[data-discussion-section]")
            await section.wait_for(state="visible")
            await self.page.wait_for_function(
                "!document.querySelector('[data-discussion-section]').hasAttribute('aria-busy')"
            )
            discuss_link = self.page.get_by_role("link", name="Discuss", exact=True)
            assert await discuss_link.get_attribute("href") == "#discussion-section-automate_boring_stuff"

            root = section.locator(f'[data-reply-id="{root_id}"]')
            child = section.locator(f'[data-reply-id="{child_id}"]')
            assert await root.locator(":scope > ol > li").count() == 1, "nested reply is not attached to its parent"
            assert await root.get_by_text("Alice Example", exact=True).count() == 1, "display name is missing"
            assert await root.get_by_text("@alice@social.example", exact=True).count() == 1, "Fediverse handle is missing"
            assert await root.locator("article > a img").get_attribute("src") == "https://social.example/avatars/alice.png", "remote avatar is missing"
            assert await child.get_by_text("Edited", exact=True).count() == 1, "edited marker is missing"
            assert await child.locator("article > a span").text_content() == "B", "fallback avatar is missing"
            assert await root.locator(".reply-content a").first.get_attribute("rel") == "nofollow ugc noopener noreferrer", "reply link rel is unsafe"
            assert await section.locator("[data-reply-count]").text_content() == "2 replies"
            warning = root.locator("details").first
            content = warning.locator(".reply-content")
            assert await warning.locator("summary").text_content() == "Networking"
            assert not await content.is_visible(), "content warning does not hide the reply"
            await warning.locator("summary").click()
            assert await content.is_visible(), "content warning does not open"
            assert await content.get_attribute("lang") == "pl"
            assert await content.locator('img[alt=":blobcat:"]').count() == 1, "custom emoji is not shown"
            assert await content.get_by_role("link", name="Image: A router").get_attribute("href") == root_id
            assert await section.locator("[data-boost-count]").text_content() == "1 boost"
        finally:
            await self.page.unroute(pattern, fulfill_discussion)

        cprint("✓ Fediverse replies render as a nested thread", "green")
    
    async def test_responsive_design(self):
        """Test like button functionality on different viewport sizes."""
        cprint("Testing responsive design...", "blue")
        
        viewports = [
            {'width': 320, 'height': 568, 'name': 'Mobile'},
            {'width': 768, 'height': 1024, 'name': 'Tablet'},
            {'width': 1920, 'height': 1080, 'name': 'Desktop'}
        ]
        
        for viewport in viewports:
            cprint(f"Testing {viewport['name']} viewport ({viewport['width']}x{viewport['height']})...", "cyan")
            
            await self.page.set_viewport_size({'width': viewport['width'], 'height': viewport['height']})
            
            url = f"{self.base_url}/posts/automate_boring_stuff"
            await self.page.goto(url)
            await self.page.wait_for_load_state("networkidle")
            
            # Take screenshot of responsive layout
            await self.take_screenshot(f"responsive_{viewport['name'].lower()}")
            
            like_button = self.reaction("heart")
            await like_button.wait_for(state="visible")
            
            # Check button is not hidden or overlapped
            button_box = await like_button.bounding_box()
            assert button_box, f"Like button not visible on {viewport['name']} viewport"
            assert button_box['width'] > 0 and button_box['height'] > 0, f"Like button has zero dimensions on {viewport['name']} viewport"
            
            cprint(f"✓ Like button visible and properly sized on {viewport['name']}", "green")


async def run_browser_e2e_tests(server, client):
    """
    Run all browser-based E2E tests.
    
    Args:
        server: NixOS test server machine
        client: NixOS test client machine  
    """
    cprint("Starting browser-based E2E tests...", "yellow", attrs=["bold"])
    
    # Run tests with xvfb-run for virtual display instead of waiting for X11
    # Set environment variables for Playwright in NixOS
    import os
    os.environ["PLAYWRIGHT_SKIP_VALIDATE_HOST_REQUIREMENTS"] = "true"
    
    tests = BlogE2ETests()
    
    try:
        await tests.setup_browser(headless=True)
        
        # Run all browser tests
        await tests.test_blog_page_loads()
        await tests.test_reaction_counts_load()
        await tests.test_smashing_reactions()
        await tests.test_javascript_error_handling()
        await tests.test_fediverse_replies_render_as_thread()
        await tests.test_responsive_design()
        await tests.test_subscribe()
        await tests.test_image_lightbox()
        
        cprint("All browser E2E tests passed! ✓", "green", attrs=["bold"])
        
    except Exception as e:
        cprint(f"Browser E2E test failed: {str(e)}", "red", attrs=["bold"])
        
        # Take screenshot for debugging
        if tests.page:
            try:
                await tests.page.screenshot(path='/tmp/test_failure.png')
                cprint("Test failure screenshot saved to /tmp/test_failure.png", "yellow")
            except:
                pass
        
        raise
    finally:
        await tests.teardown_browser()


def run_browser_tests_sync(server, client):
    """Synchronous wrapper for async browser tests."""
    asyncio.run(run_browser_e2e_tests(server, client))


async def main():
    """Main function for running browser tests as a standalone script."""
    import argparse
    import os
    
    parser = argparse.ArgumentParser(description='Run browser E2E tests')
    parser.add_argument('--url', default='http://localhost', 
                       help='Base URL of the server to test (default: http://localhost)')
    parser.add_argument('--headless', action='store_true', default=True,
                       help='Run in headless mode (default: True)')
    parser.add_argument('--help-only', action='store_true',
                       help='Just show this help and exit')
    
    args = parser.parse_args()
    
    if args.help_only:
        parser.print_help()
        return
    
    cprint(f"Running browser E2E tests against {args.url}", "yellow", attrs=["bold"])
    
    # Set environment for NixOS
    os.environ["PLAYWRIGHT_SKIP_VALIDATE_HOST_REQUIREMENTS"] = "true"
    
    tests = BlogE2ETests(base_url=args.url)
    
    try:
        await tests.setup_browser(headless=args.headless)
        
        # Run all browser tests
        await tests.test_blog_page_loads()
        await tests.test_reaction_counts_load()
        await tests.test_smashing_reactions()
        await tests.test_javascript_error_handling()
        await tests.test_fediverse_replies_render_as_thread()
        await tests.test_responsive_design()
        await tests.test_subscribe()
        await tests.test_image_lightbox()
        
        cprint("All browser E2E tests passed! ✓", "green", attrs=["bold"])
        
    except Exception as e:
        cprint(f"Browser E2E test failed: {str(e)}", "red", attrs=["bold"])
        sys.exit(1)
    finally:
        if tests.browser:
            await tests.browser.close()
        if tests.playwright:
            await tests.playwright.stop()


if __name__ == "__main__":
    try:
        from termcolor import cprint
    except ImportError:
        def cprint(text, color=None, attrs=None, file=None):
            print(text, file=file or sys.stdout)
    
    asyncio.run(main())

"""W1 questions 4 and 6: does a browser open a page, and with which error when not?

    python browser.py chrome|edge|firefox <url> <expected text> [--map HOST] [--pref NAME=VALUE ...]

Headless, through Selenium and the runner's own drivers (CHROMEWEBDRIVER, EDGEWEBDRIVER,
GECKOWEBDRIVER), with a fresh profile each run, as a new user would have.
- `--map HOST`: Chrome and Edge resolve HOST to 127.0.0.1 themselves (`--host-resolver-rules`),
  so a certificate check does not depend on DNS.
- `--pref NAME=VALUE`: a Firefox preference, for example `network.trr.mode=3`. Integers and
  true/false are typed.

Exit 0 when the page loaded and holds the expected text; otherwise exit 1 and print what came back.
"""

import os
import sys

from selenium import webdriver
from selenium.common.exceptions import WebDriverException

args = sys.argv[1:]
which, url, expected = args[0], args[1], args[2]
mapped, prefs = [], {}
i = 3
while i < len(args):
    if args[i] == "--map":
        mapped.append(args[i + 1])
    elif args[i] == "--pref":
        name, _, value = args[i + 1].partition("=")
        if value in ("true", "false"):
            prefs[name] = value == "true"
        elif value.lstrip("-").isdigit():
            prefs[name] = int(value)
        else:
            prefs[name] = value
    i += 2


def driver_path(env, exe):
    folder = os.environ.get(env)
    return os.path.join(folder, exe) if folder and os.path.exists(os.path.join(folder, exe)) else None


if which in ("chrome", "edge"):
    options = webdriver.ChromeOptions() if which == "chrome" else webdriver.EdgeOptions()
    for arg in ("--headless=new", "--no-first-run", "--no-default-browser-check", "--disable-gpu"):
        options.add_argument(arg)
    if mapped:
        rules = ", ".join(f"MAP {h} 127.0.0.1" for h in mapped)
        options.add_argument(f"--host-resolver-rules={rules}")
    if which == "chrome":
        path = driver_path("CHROMEWEBDRIVER", "chromedriver.exe")
        service = webdriver.ChromeService(executable_path=path) if path else webdriver.ChromeService()
        driver = webdriver.Chrome(options=options, service=service)
    else:
        path = driver_path("EDGEWEBDRIVER", "msedgedriver.exe")
        service = webdriver.EdgeService(executable_path=path) if path else webdriver.EdgeService()
        driver = webdriver.Edge(options=options, service=service)
else:
    options = webdriver.FirefoxOptions()
    options.add_argument("-headless")
    for name, value in prefs.items():
        options.set_preference(name, value)
    path = driver_path("GECKOWEBDRIVER", "geckodriver.exe")
    service = webdriver.FirefoxService(executable_path=path) if path else webdriver.FirefoxService()
    driver = webdriver.Firefox(options=options, service=service)

driver.set_page_load_timeout(30)
try:
    caps = driver.capabilities
    print(caps.get("browserName"), caps.get("browserVersion"))
    driver.get(url)
    title, source = driver.title, driver.page_source
    print(f"title: {title!r}")
    if expected in source:
        sys.exit(0)
    text = " ".join(source.split())
    for marker in ("NET::ERR_", "ERR_", "SEC_ERROR_", "SSL_ERROR_", "MOZILLA_PKIX_ERROR_"):
        at = text.find(marker)
        if at >= 0:
            print("error:", text[at : at + 80])
            break
    else:
        print(text[:300])
    sys.exit(1)
except WebDriverException as e:
    print(f"{type(e).__name__}: {str(e).splitlines()[0][:300]}")
    sys.exit(1)
finally:
    driver.quit()

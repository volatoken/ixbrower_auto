"use strict";

const http = require("node:http");
const { spawn } = require("node:child_process");
const { randomUUID } = require("node:crypto");
const path = require("node:path");

const HOST = process.env.ADAPTER_HOST || "127.0.0.1";
const PORT = Number(process.env.ADAPTER_PORT || 8787);
const DEFAULT_WINDOWS_DEV_BROWSER = path.join(
  process.env.APPDATA || "",
  "npm",
  "node_modules",
  "dev-browser",
  "bin",
  "dev-browser-windows-x64.exe"
);
const DEV_BROWSER_BIN =
  process.env.DEV_BROWSER_BIN ||
  (process.platform === "win32" ? DEFAULT_WINDOWS_DEV_BROWSER : "dev-browser");
const DEV_BROWSER_DEFAULT_ARGS = [];

const sessions = new Map();

function sendJson(response, statusCode, body) {
  response.writeHead(statusCode, { "Content-Type": "application/json; charset=utf-8" });
  response.end(JSON.stringify(body));
}

function readJson(request) {
  return new Promise((resolve, reject) => {
    const chunks = [];
    request.on("data", (chunk) => chunks.push(chunk));
    request.on("end", () => {
      const raw = Buffer.concat(chunks).toString("utf8");
      if (!raw.trim()) {
        resolve({});
        return;
      }
      try {
        resolve(JSON.parse(raw));
      } catch (error) {
        reject(error);
      }
    });
    request.on("error", reject);
  });
}

function adapterSessionId(profileId, debuggerEndpoint) {
  return `${profileId}__${Buffer.from(debuggerEndpoint).toString("base64url").slice(0, 24)}`;
}

function createDevBrowserArgs(sessionId, debuggerEndpoint) {
  return [
    ...DEV_BROWSER_DEFAULT_ARGS,
    "--browser",
    sessionId,
    "--timeout",
    "90",
    "--connect",
    debuggerEndpoint
  ];
}

function runDevBrowser({ sessionId, debuggerEndpoint, script, timeoutMs = 60000 }) {
  return new Promise((resolve, reject) => {
    const child = spawn(DEV_BROWSER_BIN, createDevBrowserArgs(sessionId, debuggerEndpoint), {
      stdio: ["pipe", "pipe", "pipe"],
      windowsHide: true
    });

    let stdout = "";
    let stderr = "";
    let settled = false;

    const timer = setTimeout(() => {
      if (settled) return;
      settled = true;
      child.kill("SIGTERM");
      reject(new Error(`dev-browser timed out after ${timeoutMs}ms`));
    }, timeoutMs);

    child.stdout.on("data", (chunk) => {
      stdout += chunk.toString("utf8");
    });

    child.stderr.on("data", (chunk) => {
      stderr += chunk.toString("utf8");
    });

    child.on("error", (error) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      reject(error);
    });

    child.on("close", (code) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);

      if (code !== 0) {
        reject(new Error(`dev-browser exited with code ${code}: ${stderr || stdout}`));
        return;
      }

      resolve({ stdout, stderr });
    });

    child.stdin.write(script);
    child.stdin.end();
  });
}

function extractJson(stdout) {
  const lines = stdout
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean);

  for (let index = lines.length - 1; index >= 0; index -= 1) {
    try {
      return JSON.parse(lines[index]);
    } catch (_error) {
      continue;
    }
  }

  throw new Error(`No JSON payload found in dev-browser stdout:\n${stdout}`);
}

function scriptLiteral(value) {
  return JSON.stringify(value);
}

function buildAnalyzeScript({ targetUrl, rowHints }) {
  return `
const targetUrl = ${scriptLiteral(targetUrl)};
const rowHints = ${scriptLiteral(rowHints)};
const page = await browser.getPage("main");
if (targetUrl) {
  await page.goto(targetUrl, { waitUntil: "domcontentloaded" });
}
await page.waitForLoadState("domcontentloaded");
const snapshot = await page.snapshotForAI({ depth: 3, timeout: 5000 });
const schema = await page.evaluate((input) => {
  function textOf(node) {
    return (node?.textContent || "").replace(/\\s+/g, " ").trim();
  }

  function isVisible(el) {
    if (!el) return false;
    const style = window.getComputedStyle(el);
    if (style.visibility === "hidden" || style.display === "none") return false;
    const rect = el.getBoundingClientRect();
    return rect.width > 0 && rect.height > 0;
  }

  function isEnabled(el) {
    return !el.hasAttribute("disabled") && el.getAttribute("aria-disabled") !== "true";
  }

  function sanitizeSemantic(value) {
    return String(value || "")
      .trim()
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "_")
      .replace(/^_+|_+$/g, "") || "field";
  }

  function nearbyText(el) {
    const candidates = [];
    const parent = el.parentElement;
    if (parent) {
      const labelInParent = parent.querySelector("label");
      if (labelInParent) candidates.push(textOf(labelInParent));
      candidates.push(textOf(parent.querySelector("span")));
      candidates.push(textOf(parent.querySelector("div")));
    }
    if (el.previousElementSibling) candidates.push(textOf(el.previousElementSibling));
    if (el.closest("label")) candidates.push(textOf(el.closest("label")));
    return candidates.find(Boolean) || null;
  }

  function inferLabel(el) {
    const id = el.getAttribute("id");
    const ariaLabel = el.getAttribute("aria-label");
    const labelledBy = el.getAttribute("aria-labelledby");
    if (ariaLabel) return { label: ariaLabel.trim(), reason: "aria-label" };
    if (labelledBy) {
      const labelNode = document.getElementById(labelledBy);
      const value = textOf(labelNode);
      if (value) return { label: value, reason: "aria-labelledby" };
    }
    if (id) {
      const explicit = document.querySelector(\`label[for="\${id}"]\`);
      const value = textOf(explicit);
      if (value) return { label: value, reason: "label[for]" };
    }
    const nearby = nearbyText(el);
    if (nearby) return { label: nearby, reason: "nearby-text" };
    return { label: null, reason: "unresolved" };
  }

  function inferSemantic(el, labelValue) {
    const name = el.getAttribute("name");
    const id = el.getAttribute("id");
    const placeholder = el.getAttribute("placeholder");
    const ariaLabel = el.getAttribute("aria-label");
    const candidates = [
      [name, "name"],
      [id, "id"],
      [labelValue, "label"],
      [placeholder, "placeholder"],
      [ariaLabel, "aria-label"]
    ];
    const chosen = candidates.find(([value]) => value && String(value).trim());
    return chosen
      ? { semantic: sanitizeSemantic(chosen[0]), reason: chosen[1] }
      : { semantic: "field", reason: "fallback-default" };
  }

  function locatorFromElement(el) {
    const name = el.getAttribute("name");
    const id = el.getAttribute("id");
    const placeholder = el.getAttribute("placeholder");
    const inferred = inferLabel(el);
    const semanticInfo = inferSemantic(el, inferred.label);

    const fallback = [];
    if (id) fallback.push({ strategy: "Id", value: id });
    if (name) fallback.push({ strategy: "Css", value: \`[name="\${name}"]\` });
    if (name) fallback.push({ strategy: "XPath", value: \`//*[@name='\${name}']\` });
    if (id) fallback.push({ strategy: "XPath", value: \`//*[@id='\${id}']\` });

    let primary = { strategy: "Css", value: "input,textarea,select" };
    if (name) primary = { strategy: "Name", value: name };
    else if (id) primary = { strategy: "Id", value: id };
    else if (inferred.label) primary = { strategy: "Label", value: inferred.label };
    else if (placeholder) primary = { strategy: "Placeholder", value: placeholder };

    const tagName = el.tagName.toLowerCase();
    let inputKind = "Unknown";
    if (tagName === "textarea") inputKind = "TextArea";
    else if (tagName === "select") inputKind = "Select";
    else {
      const type = (el.getAttribute("type") || "text").toLowerCase();
      if (type === "checkbox") inputKind = "Checkbox";
      else if (type === "radio") inputKind = "Radio";
      else inputKind = "Text";
    }

    const hintBoost = input.rowHints.includes(semanticInfo.semantic) ? 0.12 : 0;
    const labelBoost = inferred.label ? 0.06 : 0;
    const confidence = Math.min(0.98, 0.72 + hintBoost + labelBoost + (isVisible(el) ? 0.05 : 0));

    return {
      field_id: "field_" + semanticInfo.semantic,
      semantic_name: semanticInfo.semantic,
      label: inferred.label || null,
      placeholder: placeholder || null,
      inference_reason: \`\${semanticInfo.reason};label=\${inferred.reason}\`,
      input_kind: inputKind,
      primary_locator: primary,
      fallback_locators: fallback,
      confidence_score: confidence
    };
  }

  function buttonScore(el, formFieldCount) {
    const text = (el.innerText || el.value || "").trim().toLowerCase();
    let score = 0.4;
    if (isVisible(el)) score += 0.2;
    if (isEnabled(el)) score += 0.1;
    if (text.includes("next")) score += 0.25;
    if (text.includes("continue")) score += 0.22;
    if (text.includes("submit")) score += 0.18;
    if (text.includes("create")) score += 0.15;
    if (formFieldCount > 0) score += 0.05;
    return Math.min(0.99, score);
  }

  function currentStepTitleFor(form) {
    const scoped = form.querySelector("h1,h2,h3,legend,[role='heading']");
    if (textOf(scoped)) return textOf(scoped);
    const parentHeading = form.closest("section,div")?.querySelector("h1,h2,h3,[role='heading']");
    if (textOf(parentHeading)) return textOf(parentHeading);
    return textOf(document.querySelector("h1,h2"));
  }

  const bodyText = textOf(document.body);
  const forms = [...document.querySelectorAll("form")];
  const sourceForms = forms.length ? forms : [document.body];
  const mappedForms = sourceForms.map((form, index) => {
    const fields = [...form.querySelectorAll("input, textarea, select")]
      .filter((el) => !["hidden", "submit", "button"].includes((el.getAttribute("type") || "").toLowerCase()))
      .filter((el) => isVisible(el))
      .map(locatorFromElement);

    const submitCandidates = [...form.querySelectorAll("button, input[type='submit'], input[type='button']")]
      .filter((el) => isVisible(el));
    const submit_buttons = submitCandidates
      .map((el, idx) => {
        const text = (el.innerText || el.value || "Submit").trim();
        const score = buttonScore(el, fields.length);
        return {
          element_id: \`submit_\${index}_\${idx}\`,
          text,
          role: el.getAttribute("role") || "button",
          visible: isVisible(el),
          enabled: isEnabled(el),
          candidate_score: score,
          primary_locator: el.type === "submit"
            ? { strategy: "Css", value: "input[type='submit']" }
            : { strategy: "Text", value: text || "Submit" },
          fallback_locators: [
            { strategy: "Css", value: "button[type='submit']" },
            { strategy: "XPath", value: "//button[@type='submit' or normalize-space()='Submit']" }
          ],
          confidence_score: score
        };
      })
      .sort((a, b) => (b.candidate_score || 0) - (a.candidate_score || 0))
      .slice(0, 5);

    return {
      form_id: \`form_\${index + 1}\`,
      name: form.getAttribute("name") || form.getAttribute("id") || "auto-detected-form",
      fields,
      submit_buttons,
      step_title: currentStepTitleFor(form)
    };
  });

  const activeForm = mappedForms.find((form) => form.fields.length > 0 || form.submit_buttons.length > 0) || mappedForms[0];
  const nextStepHints = [];
  if (/password/i.test(bodyText)) nextStepHints.push("password_step_likely");
  if (/verification|code|confirm/i.test(bodyText)) nextStepHints.push("verification_step_possible");
  if (/name/i.test(bodyText)) nextStepHints.push("profile_name_step_possible");

  const analysisNotes = [];
  if (activeForm?.step_title) analysisNotes.push(\`current-step-title: \${activeForm.step_title}\`);
  if (activeForm?.fields?.length) {
    analysisNotes.push(\`detected-fields: \${activeForm.fields.map((field) => field.semantic_name).join(", ")}\`);
  }
  if (activeForm?.submit_buttons?.length) {
    analysisNotes.push(
      "submit-candidates: " + activeForm.submit_buttons
        .map((button) => \`\${button.text || "unnamed"}(\${button.candidate_score})\`)
        .join(", ")
    );
  }

  return {
    page_signature: [location.pathname, mappedForms.length, document.querySelectorAll("input,textarea,select").length].join(":"),
    url: location.href,
    page_heading: textOf(document.querySelector("h1,h2")),
    current_step_title: activeForm?.step_title || null,
    next_step_hints: nextStepHints,
    analysis_notes: analysisNotes,
    forms: mappedForms.map(({ step_title, ...rest }) => rest)
  };
}, { rowHints });

console.log(JSON.stringify({ schema, snapshot_full: snapshot.full || "" }));
`;
}

function buildExecuteScript({ targetUrl, row, plan }) {
  return `
const targetUrl = ${scriptLiteral(targetUrl)};
const row = ${scriptLiteral(row)};
const plan = ${scriptLiteral(plan)};
const page = await browser.getPage("main");
if (targetUrl) {
  await page.goto(targetUrl, { waitUntil: "domcontentloaded" });
}
await page.waitForLoadState("domcontentloaded");

function normalizeLocator(locator) {
  switch (locator.strategy) {
    case "DataTestId":
      return page.getByTestId(locator.value);
    case "Id":
      return page.locator(\`[id="\${locator.value.replace(/"/g, '\\"')}"]\`);
    case "Name":
      return page.locator(\`[name="\${locator.value.replace(/"/g, '\\"')}"]\`);
    case "Label":
      return page.getByLabel(locator.value, { exact: false });
    case "Placeholder":
      return page.getByPlaceholder(locator.value, { exact: false });
    case "XPath":
      return page.locator(\`xpath=\${locator.value}\`);
    case "Text":
      return page.getByText(locator.value, { exact: false });
    case "Css":
    default:
      return page.locator(locator.value);
  }
}

function classifyFailure(message) {
  const lower = String(message || "").toLowerCase();
  if (lower.includes("not found") || lower.includes("strict mode violation") || lower.includes("locator")) return "ElementNotFound";
  if (lower.includes("detached")) return "ElementDetached";
  if (lower.includes("click")) return "NotClickable";
  if (lower.includes("timeout")) return "NavigationTimeout";
  if (lower.includes("validation")) return "ValidationError";
  if (lower.includes("dom")) return "DomChanged";
  return "Unknown";
}

async function performAction(step, locator) {
  const handle = normalizeLocator(locator).first();
  const action = step.action;
  if (action && typeof action === "object" && "FillField" in action) {
    const value = row.values[action.FillField.source_column] ?? "";
    await handle.fill(String(value));
    return \`filled \${action.FillField.source_column}\`;
  }
  if (action && typeof action === "object" && "SelectOption" in action) {
    const value = row.values[action.SelectOption.source_column] ?? "";
    await handle.selectOption({ label: String(value) }).catch(async () => {
      await handle.selectOption(String(value));
    });
    return \`selected \${action.SelectOption.source_column}\`;
  }
  if (action && typeof action === "object" && "ToggleCheck" in action) {
    const value = String(row.values[action.ToggleCheck.source_column] ?? "").toLowerCase();
    if (["1","true","yes","on"].includes(value)) await handle.check();
    else await handle.uncheck();
    return \`toggled \${action.ToggleCheck.source_column}\`;
  }
  if (action === "Submit" || action === "Click") {
    await handle.click();
    return "clicked";
  }
  if (action === "WaitStable") {
    await page.waitForLoadState("domcontentloaded");
    for (const selector of plan.stable_wait_selectors || []) {
      try {
        await page.locator(selector).first().waitFor({ state: "attached", timeout: 2500 });
        break;
      } catch (_waitError) {}
    }
    return "waited for domcontentloaded";
  }
  if (action === "Validate") {
    const errorSelectors = Array.isArray(plan.error_selectors) && plan.error_selectors.length
      ? plan.error_selectors
      : ["[aria-invalid='true']", ".error", ".field-error", "[role='alert']"];
    const successSelectors = Array.isArray(plan.success_selectors) ? plan.success_selectors : [];

    let invalidCount = 0;
    for (const selector of errorSelectors) {
      invalidCount += await page.locator(selector).count().catch(() => 0);
    }
    if (invalidCount > 0) throw new Error("validation error detected on form");

    if (successSelectors.length > 0) {
      for (const selector of successSelectors) {
        const successCount = await page.locator(selector).count().catch(() => 0);
        if (successCount > 0) {
          return \`validation passed via success selector \${selector}\`;
        }
      }
      throw new Error("success marker not found after submit");
    }

    return "validation passed";
  }
  return "noop";
}

const attempts = [];
let finalStatus = "Succeeded";
let finalError = null;
let domSnapshotPath = null;
let htmlSnapshotPath = null;

for (const step of plan.steps) {
  if (finalError) break;

  if (step.action === "OpenPage") {
    attempts.push({
      step_id: step.step_id,
      status: "Succeeded",
      attempt_no: 1,
      locator_used: step.primary_locator,
      failure_kind: null,
      notes: "page already opened in live adapter",
      screenshot_path: null
    });
    continue;
  }

  const candidates = [step.primary_locator, ...(step.fallback_locators || [])];
  let succeeded = false;

  for (let index = 0; index < candidates.length; index += 1) {
    const locator = candidates[index];
    try {
      const note = await performAction(step, locator);
      attempts.push({
        step_id: step.step_id,
        status: "Succeeded",
        attempt_no: index + 1,
        locator_used: locator,
        failure_kind: null,
        notes: index === 0 ? note : \`healed via \${locator.strategy}: \${note}\`,
        screenshot_path: null
      });
      succeeded = true;
      break;
    } catch (error) {
      let screenshotPath = null;
      try {
        screenshotPath = await saveScreenshot(
          await page.screenshot(),
          \`\${row.row_id}_\${step.step_id}_attempt_\${index + 1}.png\`
        );
      } catch (_screenshotError) {}
      attempts.push({
        step_id: step.step_id,
        status: "Failed",
        attempt_no: index + 1,
        locator_used: locator,
        failure_kind: classifyFailure(error.message),
        notes: String(error.message || error),
        screenshot_path: screenshotPath
      });
    }
  }

  if (!succeeded) {
    finalStatus = "Failed";
    finalError = \`step \${step.step_id} failed after locator retries\`;
    try {
      const snapshot = await page.snapshotForAI({ depth: 3, timeout: 5000 });
      domSnapshotPath = await writeFile(\`\${row.row_id}_dom_snapshot.txt\`, snapshot.full || "");
    } catch (_snapshotError) {}
    try {
      htmlSnapshotPath = await writeFile(\`\${row.row_id}_page.html\`, await page.content());
    } catch (_htmlError) {}
  }
}

console.log(JSON.stringify({
  result: {
    row_id: row.row_id,
    status: finalStatus,
    used_profile_id: null,
    step_attempts: attempts,
    final_error: finalError,
    dom_snapshot_path: domSnapshotPath,
    html_snapshot_path: htmlSnapshotPath
  }
}));
`;
}

const server = http.createServer(async (request, response) => {
  try {
    if (request.method === "GET" && request.url === "/health") {
      sendJson(response, 200, {
        ok: true,
        service: "ix-autofill-dev-browser-adapter",
        devBrowserBin: DEV_BROWSER_BIN,
        sessions: sessions.size
      });
      return;
    }

    if (request.method === "POST" && request.url === "/connect") {
      const body = await readJson(request);
      const sessionId = adapterSessionId(body.profileId || randomUUID(), body.debuggerEndpoint || "auto");
      sessions.set(sessionId, {
        profileId: body.profileId || null,
        debuggerEndpoint: body.debuggerEndpoint || null,
        targetUrl: body.targetUrl || null
      });
      sendJson(response, 200, {
        ok: true,
        sessionId,
        attachMode: "connect"
      });
      return;
    }

    if (request.method === "POST" && request.url === "/analyze_page") {
      const body = await readJson(request);
      const session = sessions.get(body.sessionId);
      if (!session) {
        sendJson(response, 404, { error: "unknown sessionId" });
        return;
      }

      const result = await runDevBrowser({
        sessionId: body.sessionId,
        debuggerEndpoint: session.debuggerEndpoint,
        script: buildAnalyzeScript({
          targetUrl: body.targetUrl || session.targetUrl,
          rowHints: Array.isArray(body.rowHints) ? body.rowHints : []
        }),
        timeoutMs: 120000
      });

      sendJson(response, 200, extractJson(result.stdout));
      return;
    }

    if (request.method === "POST" && request.url === "/execute_row") {
      const body = await readJson(request);
      const session = sessions.get(body.sessionId);
      if (!session) {
        sendJson(response, 404, { error: "unknown sessionId" });
        return;
      }

      const result = await runDevBrowser({
        sessionId: body.sessionId,
        debuggerEndpoint: session.debuggerEndpoint,
        script: buildExecuteScript({
          targetUrl: body.targetUrl || session.targetUrl,
          row: body.row,
          plan: body.plan
        }),
        timeoutMs: 120000
      });

      sendJson(response, 200, extractJson(result.stdout));
      return;
    }

    sendJson(response, 404, { error: "not found" });
  } catch (error) {
    sendJson(response, 500, {
      error: error.message || String(error)
    });
  }
});

server.listen(PORT, HOST, () => {
  console.log(JSON.stringify({
    ok: true,
    host: HOST,
    port: PORT,
    service: "ix-autofill-dev-browser-adapter"
  }));
});

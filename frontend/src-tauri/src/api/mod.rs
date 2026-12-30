use std::collections::HashMap;
use std::fs;
use std::io::Cursor;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread;
use std::time::Instant;

use rand::RngCore;
use rusqlite::{params, Connection};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use tiny_http::{Header, Response, Server, StatusCode};

use crate::db;
use crate::diagnostics;

mod catalog;
mod customers_inventory;
mod dashboard_reports_users_settings;
#[cfg(test)]
mod purchase_cost_parity_tests;
mod sales;

const MAX_BODY_BYTES: usize = 20 * 1024 * 1024;

static ACTIVE_SERVER: OnceLock<Mutex<Option<ApiServer>>> = OnceLock::new();
static HEADLESS_SLOT: OnceLock<Arc<ServerSlot>> = OnceLock::new();

fn active_server_slot() -> &'static Mutex<Option<ApiServer>> {
    ACTIVE_SERVER.get_or_init(|| Mutex::new(None))
}

fn headless_slot() -> &'static Arc<ServerSlot> {
    HEADLESS_SLOT.get_or_init(ServerSlot::new)
}

pub struct ApiState {
    conn: Mutex<Connection>,
    media_dir: PathBuf,
}

struct ServerSlotState {
    current: Option<Arc<ApiState>>,
    active_requests: usize,
}

struct ServerSlot {
    state: Mutex<ServerSlotState>,
    idle: Condvar,
}

impl ServerSlot {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(ServerSlotState {
                current: None,
                active_requests: 0,
            }),
            idle: Condvar::new(),
        })
    }

    fn begin_request(&self) -> Option<Arc<ApiState>> {
        let mut guard = self.state.lock().ok()?;
        let state = guard.current.as_ref()?.clone();
        guard.active_requests += 1;
        Some(state)
    }

    fn end_request(&self, state: Option<Arc<ApiState>>) {
        let had_state = state.is_some();
        drop(state);
        if !had_state {
            return;
        }
        let mut guard = match self.state.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        guard.active_requests -= 1;
        if guard.active_requests == 0 {
            self.idle.notify_all();
        }
    }

    fn suspend(&self) -> Result<(), String> {
        let previous = {
            let mut guard = self.state.lock().map_err(|e| e.to_string())?;
            guard.current.take()
        };
        let mut guard = self.state.lock().map_err(|e| e.to_string())?;
        while guard.active_requests > 0 {
            guard = self.idle.wait(guard).map_err(|e| e.to_string())?;
        }
        drop(guard);
        drop(previous);
        Ok(())
    }

    fn resume(&self, conn: Connection, media_dir: PathBuf) -> Result<(), String> {
        let mut guard = self.state.lock().map_err(|e| e.to_string())?;
        guard.current = Some(Arc::new(ApiState {
            conn: Mutex::new(conn),
            media_dir,
        }));
        Ok(())
    }
}

pub struct ApiServer {
    slot: Arc<ServerSlot>,
    server: Arc<Server>,
    base: String,
    thread: Option<thread::JoinHandle<()>>,
}

impl ApiServer {
    pub fn base_url(&self) -> &str {
        &self.base
    }

    pub fn suspend(&self) -> Result<(), String> {
        self.slot.suspend()
    }

    pub fn resume(&self, conn: Connection, media_dir: PathBuf) -> Result<(), String> {
        self.slot.resume(conn, media_dir)
    }

    pub fn restore_database(
        &self,
        db_path: &Path,
        media_dir: PathBuf,
        backup_dir: &Path,
        backup_path: &Path,
    ) -> Result<(), String> {
        restore_database_with(&self.slot, db_path, media_dir, backup_dir, backup_path)
    }
}

impl Drop for ApiServer {
    fn drop(&mut self) {
        self.server.unblock();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        let _ = self.slot.suspend();
    }
}

pub struct ApiResponse {
    pub status: u16,
    pub content_type: &'static str,
    pub body: Vec<u8>,
}

impl ApiResponse {
    pub fn with_status(mut self, status: u16) -> Self {
        self.status = status;
        self
    }
}

#[derive(Clone)]
pub struct AuthUser {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub phone: Option<String>,
    pub is_active: bool,
    pub permissions: Vec<String>,
}

impl AuthUser {
    pub fn has_permission(&self, slug: &str) -> bool {
        self.permissions.iter().any(|p| p == slug)
    }

    fn payload(&self) -> Value {
        json!({
            "id": self.id,
            "name": self.name,
            "email": self.email,
            "phone": self.phone,
            "is_active": self.is_active,
            "permissions": self.permissions,
        })
    }
}

fn json_response(status: u16, value: Value) -> ApiResponse {
    ApiResponse {
        status,
        content_type: "application/json",
        body: serde_json::to_vec(&value).unwrap_or_else(|_| b"{}".to_vec()),
    }
}

fn error_response(status: u16, message: &str) -> ApiResponse {
    json_response(status, json!({ "message": message }))
}

fn validation_response(errors: Map<String, Value>) -> ApiResponse {
    let mut messages = Vec::new();
    for value in errors.values() {
        if let Some(items) = value.as_array() {
            for item in items {
                if let Some(message) = item.as_str() {
                    messages.push(message.to_string());
                }
            }
        } else if let Some(message) = value.as_str() {
            messages.push(message.to_string());
        }
    }
    let message = match messages.len() {
        0 => "The given data was invalid.".to_string(),
        1 => messages.remove(0),
        total => {
            let first = messages.remove(0);
            let remaining = total - 1;
            let plural = if remaining == 1 { "error" } else { "errors" };
            format!("{} (and {} more {})", first, remaining, plural)
        }
    };
    json_response(422, json!({ "message": message, "errors": errors }))
}

fn parse_json(body: &[u8]) -> Result<Map<String, Value>, ApiResponse> {
    if body.is_empty() {
        return Ok(Map::new());
    }
    match serde_json::from_slice::<Value>(body) {
        Ok(Value::Object(map)) => Ok(map),
        _ => Err(error_response(422, "Invalid JSON payload.")),
    }
}

pub fn query_map(url: &str) -> HashMap<String, String> {
    let query = url.split_once('?').map(|(_, q)| q).unwrap_or("");
    let mut out = HashMap::new();
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        out.insert(
            percent_decode(k).unwrap_or_else(|_| k.to_string()),
            percent_decode(v).unwrap_or_else(|_| v.to_string()),
        );
    }
    out
}

pub fn bool_param(query: &HashMap<String, String>, key: &str) -> bool {
    matches!(
        query.get(key).map(|s| s.as_str()),
        Some("1") | Some("true") | Some("True") | Some("on") | Some("yes")
    )
}

pub fn i64_param(query: &HashMap<String, String>, key: &str) -> Option<i64> {
    query.get(key).and_then(|s| s.parse::<i64>().ok())
}

pub fn paginate_response(items: Vec<Value>, total: i64, page: i64, per_page: i64) -> Value {
    let last_page = ((total + per_page - 1) / per_page).max(1);
    let from = if total > 0 {
        (page - 1) * per_page + 1
    } else {
        0
    };
    let to = (page * per_page).min(total);
    json!({
        "data": items,
        "current_page": page,
        "last_page": last_page,
        "per_page": per_page,
        "total": total,
        "from": from,
        "to": to,
        "prev_page_url": if page > 1 { json!(format!("?page={}", page - 1)) } else { Value::Null },
        "next_page_url": if page < last_page { json!(format!("?page={}", page + 1)) } else { Value::Null },
    })
}

pub fn parse_form(
    body: &[u8],
    content_type: &str,
) -> Result<(Map<String, Value>, Option<(String, Vec<u8>)>), ApiResponse> {
    let lower = content_type.to_ascii_lowercase();
    if lower.starts_with("application/x-www-form-urlencoded") {
        let text = String::from_utf8_lossy(body);
        let mut map = Map::new();
        for pair in text.split('&') {
            if pair.is_empty() {
                continue;
            }
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            let key = percent_decode(k).unwrap_or_else(|_| k.to_string());
            let val = percent_decode(v).unwrap_or_else(|_| v.to_string());
            insert_form_value(&mut map, &key, val);
        }
        return Ok((map, None));
    }

    let boundary = content_type
        .split("boundary=")
        .nth(1)
        .and_then(|b| b.split(';').next())
        .map(|b| b.trim().trim_matches('"').to_string())
        .ok_or_else(|| error_response(422, "Missing multipart boundary."))?;
    let delimiter = format!("--{}", boundary);
    let mut map = Map::new();
    let mut file: Option<(String, Vec<u8>)> = None;

    for section in split_bytes(body, delimiter.as_bytes()).into_iter().skip(1) {
        let section = section.strip_prefix(b"\r\n").unwrap_or(section);
        let section = section.strip_suffix(b"\r\n").unwrap_or(section);
        if section.is_empty() || section == b"--" {
            continue;
        }
        let (head, data) = match find_subsequence(section, b"\r\n\r\n") {
            Some(idx) => (&section[..idx], &section[idx + 4..]),
            None => continue,
        };
        let head_text = String::from_utf8_lossy(head);
        let name = header_param(&head_text, "name").unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        if let Some(filename) = header_param(&head_text, "filename") {
            if !filename.is_empty() {
                file = Some((filename, data.to_vec()));
                continue;
            }
        }
        let val = String::from_utf8_lossy(data).to_string();
        insert_form_value(&mut map, &name, val);
    }
    Ok((map, file))
}

fn insert_form_value(map: &mut Map<String, Value>, key: &str, value: String) {
    if let Some(array_key) = key.strip_suffix("[]") {
        let entry = map
            .entry(array_key.to_string())
            .or_insert_with(|| json!([]));
        if let Some(arr) = entry.as_array_mut() {
            arr.push(Value::String(value));
        }
        return;
    }
    map.insert(key.to_string(), Value::String(value));
}

fn header_param(head: &str, param: &str) -> Option<String> {
    for line in head.lines() {
        if let Some((_, rest)) = line.split_once("Content-Disposition:") {
            let marker = format!("{}=\"", param);
            if let Some(start) = rest.find(&marker) {
                let after = &rest[start + marker.len()..];
                if let Some(end) = after.find('"') {
                    return Some(after[..end].to_string());
                }
            }
        }
    }
    None
}

fn find_subsequence(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn split_bytes<'a>(haystack: &'a [u8], needle: &[u8]) -> Vec<&'a [u8]> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut pos = 0;
    while let Some(offset) = find_subsequence(&haystack[start..], needle) {
        let abs = start + offset;
        out.push(&haystack[start..abs]);
        start = abs + needle.len();
        pos = start;
    }
    if pos <= haystack.len() {
        out.push(&haystack[start..]);
    }
    out
}

fn str_field<'a>(data: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    data.get(key).and_then(|v| v.as_str())
}

#[allow(dead_code)]
fn i64_field(data: &Map<String, Value>, key: &str) -> Option<i64> {
    data.get(key).and_then(|v| {
        v.as_i64()
            .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
    })
}

fn valid_email(email: &str) -> bool {
    let trimmed = email.trim();
    !trimmed.is_empty()
        && !trimmed.contains(char::is_whitespace)
        && trimmed.matches('@').count() == 1
        && trimmed
            .split_once('@')
            .map_or(false, |(_, host)| host.contains('.'))
}

fn sha256_hex(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    hex_encode(&hasher.finalize())
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn random_hex(len: usize) -> String {
    let mut bytes = vec![0u8; len];
    rand::thread_rng().fill_bytes(&mut bytes);
    hex_encode(&bytes)
}

fn verify_password(password: &str, hash: &str) -> bool {
    let normalized = if let Some(rest) = hash.strip_prefix("$2y$") {
        format!("$2b${}", rest)
    } else {
        hash.to_string()
    };
    bcrypt::verify(password, &normalized).unwrap_or(false)
}

fn load_user_permissions(conn: &Connection, user_id: i64) -> Result<Vec<String>, String> {
    conn.prepare(
        "SELECT p.slug FROM permissions p
         JOIN permission_user pu ON pu.permission_id = p.id
         WHERE pu.user_id = ?1 ORDER BY p.slug",
    )
    .map_err(|e| e.to_string())?
    .query_map([user_id], |row| row.get(0))
    .map_err(|e| e.to_string())?
    .collect::<Result<Vec<String>, _>>()
    .map_err(|e| e.to_string())
}

fn authenticate(conn: &Connection, auth: Option<&str>) -> Result<AuthUser, ApiResponse> {
    let bearer = auth
        .and_then(|h| h.strip_prefix("Bearer "))
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| error_response(401, "Unauthenticated."))?;
    let token_hash = sha256_hex(bearer);
    let row: Option<(i64, String, String, Option<String>, i64, i64)> = conn
        .query_row(
            "SELECT u.id, u.name, u.email, u.phone, u.is_active, t.id
             FROM personal_access_tokens t
             JOIN users u ON u.id = t.tokenable_id AND t.tokenable_type = 'App\\Models\\User'
             WHERE t.token = ?1 AND (t.expires_at IS NULL OR t.expires_at > datetime('now'))",
            [token_hash],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            },
        )
        .ok();
    let (id, name, email, phone, is_active, _token_id) =
        row.ok_or_else(|| error_response(401, "Unauthenticated."))?;
    if is_active != 1 {
        return Err(error_response(401, "Unauthenticated."));
    }
    let permissions =
        load_user_permissions(conn, id).map_err(|_| error_response(500, "Database error."))?;
    Ok(AuthUser {
        id,
        name,
        email,
        phone,
        is_active: true,
        permissions,
    })
}

fn login(conn: &mut Connection, body: &[u8], remote_ip: &str, user_agent: &str) -> ApiResponse {
    let data = match parse_json(body) {
        Ok(d) => d,
        Err(e) => return e,
    };
    let mut errors = Map::new();
    let email = str_field(&data, "email").unwrap_or("").trim().to_string();
    let password = str_field(&data, "password").unwrap_or("");
    if email.is_empty() || !valid_email(&email) {
        errors.insert("email".into(), json!(["The email field is required."]));
    }
    if password.is_empty() {
        errors.insert(
            "password".into(),
            json!(["The password field is required."]),
        );
    }
    if let Some(device) = str_field(&data, "device_name") {
        if device.len() > 100 {
            errors.insert(
                "device_name".into(),
                json!(["The device name may not be greater than 100 characters."]),
            );
        }
    }
    if !errors.is_empty() {
        return validation_response(errors);
    }

    let found: Option<(i64, String, Option<String>, i64)> = conn
        .query_row(
            "SELECT id, password, phone, is_active FROM users WHERE email = ?1",
            [&email],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .ok();
    let (user_id, password_hash, phone, is_active) = match found {
        Some(v) => v,
        None => {
            let mut errors = Map::new();
            errors.insert("email".into(), json!(["Invalid credentials."]));
            return validation_response(errors);
        }
    };
    if !verify_password(password, &password_hash) {
        let mut errors = Map::new();
        errors.insert("email".into(), json!(["Invalid credentials."]));
        return validation_response(errors);
    }
    if is_active != 1 {
        let mut errors = Map::new();
        errors.insert("email".into(), json!(["Account is disabled."]));
        return validation_response(errors);
    }

    let device_name = str_field(&data, "device_name").unwrap_or("web");
    let random = random_hex(32);
    let tx = match conn.transaction() {
        Ok(t) => t,
        Err(e) => return error_response(500, &e.to_string()),
    };
    let _ = tx.execute(
        "INSERT INTO personal_access_tokens (tokenable_type, tokenable_id, name, token, created_at, updated_at)
         VALUES ('App\\Models\\User', ?1, ?2, ?3, datetime('now'), datetime('now'))",
        params![user_id, device_name, sha256_hex(&random)],
    );
    let token_id = tx.last_insert_rowid();
    let plain_token = format!("{}|{}", token_id, random);
    let _ = tx.execute(
        "UPDATE personal_access_tokens SET token = ?1 WHERE id = ?2",
        params![sha256_hex(&plain_token), token_id],
    );
    let _ = tx.execute(
        "INSERT INTO login_histories (user_id, ip_address, user_agent, logged_in_at, created_at, updated_at)
         VALUES (?1, ?2, ?3, datetime('now'), datetime('now'), datetime('now'))",
        params![user_id, remote_ip, &user_agent[..user_agent.len().min(255)]],
    );
    if let Err(e) = tx.commit() {
        return error_response(500, &e.to_string());
    }

    let permissions = match load_user_permissions(conn, user_id) {
        Ok(p) => p,
        Err(e) => return error_response(500, &e),
    };
    let name: String = conn
        .query_row("SELECT name FROM users WHERE id = ?1", [user_id], |r| {
            r.get(0)
        })
        .unwrap_or_default();
    let user = AuthUser {
        id: user_id,
        name,
        email,
        phone,
        is_active: true,
        permissions,
    };
    json_response(200, json!({ "token": plain_token, "user": user.payload() }))
}

fn logout(conn: &mut Connection, auth: Option<&str>) -> ApiResponse {
    let user = match authenticate(conn, auth) {
        Ok(u) => u,
        Err(e) => return e,
    };
    let bearer = auth.unwrap().strip_prefix("Bearer ").unwrap().trim();
    let token_hash = sha256_hex(bearer);
    let _ = conn.execute(
        "DELETE FROM personal_access_tokens WHERE token = ?1",
        [token_hash],
    );
    let _ = conn.execute(
        "UPDATE login_histories SET logged_out_at = datetime('now'), updated_at = datetime('now')
         WHERE id = (SELECT MAX(id) FROM login_histories WHERE user_id = ?1 AND logged_out_at IS NULL)",
        [user.id],
    );
    json_response(200, json!({ "message": "Logged out" }))
}

fn me(conn: &Connection, auth: Option<&str>) -> ApiResponse {
    match authenticate(conn, auth) {
        Ok(user) => json_response(200, json!({ "user": user.payload() })),
        Err(e) => e,
    }
}

fn users_permissions(conn: &Connection, auth: Option<&str>) -> ApiResponse {
    let user = match authenticate(conn, auth) {
        Ok(u) => u,
        Err(e) => return e,
    };
    if !user.has_permission("users.manage") {
        return error_response(403, "This action is unauthorized.");
    }
    let mut stmt = match conn.prepare(
        "SELECT id, name, slug, \"group\", created_at, updated_at FROM permissions ORDER BY \"group\", name",
    ) {
        Ok(s) => s,
        Err(e) => return error_response(500, &e.to_string()),
    };
    let rows = stmt
        .query_map([], |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "name": r.get::<_, String>(1)?,
                "slug": r.get::<_, String>(2)?,
                "group": r.get::<_, Option<String>>(3)?,
                "created_at": r.get::<_, String>(4)?,
                "updated_at": r.get::<_, String>(5)?,
            }))
        })
        .map_err(|e| e.to_string())
        .and_then(|iter| {
            iter.collect::<Result<Vec<Value>, _>>()
                .map_err(|e| e.to_string())
        });
    match rows {
        Ok(data) => json_response(200, json!({ "data": data })),
        Err(e) => error_response(500, &e),
    }
}

fn content_type_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "pdf" => "application/pdf",
        _ => "application/octet-stream",
    }
}

fn serve_storage(media_dir: &Path, url: &str) -> ApiResponse {
    let encoded = url.trim_start_matches("/storage/");
    let decoded = match percent_decode(encoded) {
        Ok(s) => s,
        Err(_) => return error_response(400, "Invalid path."),
    };
    if decoded.contains("..") || decoded.starts_with('/') || decoded.contains('\\') {
        return error_response(404, "Not found.");
    }
    let target = media_dir.join(&decoded);
    let base = match fs::canonicalize(media_dir) {
        Ok(b) => b,
        Err(_) => return error_response(404, "Not found."),
    };
    let canonical = match fs::canonicalize(&target) {
        Ok(p) => p,
        Err(_) => return error_response(404, "Not found."),
    };
    if !canonical.starts_with(&base) || !canonical.is_file() {
        return error_response(404, "Not found.");
    }
    match fs::read(&canonical) {
        Ok(bytes) => ApiResponse {
            status: 200,
            content_type: content_type_for(&canonical),
            body: bytes,
        },
        Err(_) => error_response(404, "Not found."),
    }
}

fn percent_decode(input: &str) -> Result<String, ()> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return Err(());
            }
            let hi = (bytes[i + 1] as char).to_digit(16).ok_or(())?;
            let lo = (bytes[i + 2] as char).to_digit(16).ok_or(())?;
            out.push(((hi << 4) | lo) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|_| ())
}

pub fn dispatch(
    state: &ApiState,
    method: &str,
    url: &str,
    content_type: &str,
    auth: Option<&str>,
    body: &[u8],
    remote_ip: &str,
    user_agent: &str,
) -> ApiResponse {
    let path = url.split('?').next().unwrap_or(url);
    let method = method.to_ascii_uppercase();
    let query = query_map(url);

    if path.starts_with("/storage/") && method == "GET" {
        return serve_storage(&state.media_dir, path);
    }
    let relative = match path.strip_prefix("/api/v1") {
        Some(r) => r,
        None => return error_response(404, "Not found."),
    };

    let mut conn = match state.conn.lock() {
        Ok(c) => c,
        Err(_) => return error_response(500, "Database lock error."),
    };

    match (method.as_str(), relative) {
        ("POST", "/login") => login(&mut conn, body, remote_ip, user_agent),
        ("POST", "/logout") => logout(&mut conn, auth),
        ("GET", "/me") => me(&conn, auth),
        ("GET", "/users/permissions") => users_permissions(&conn, auth),
        ("POST", "/settings/logo") => {
            let user = match authenticate(&conn, auth) {
                Ok(u) => u,
                Err(e) => return e,
            };
            dashboard_reports_users_settings::settings_logo_upload(
                &state.media_dir,
                &conn,
                &user,
                content_type,
                body,
            )
        }
        ("DELETE", "/settings/logo") => {
            let user = match authenticate(&conn, auth) {
                Ok(u) => u,
                Err(e) => return e,
            };
            dashboard_reports_users_settings::settings_logo_delete(&state.media_dir, &conn, &user)
        }
        _ => catalog::handle(
            &state.media_dir,
            &mut conn,
            &method,
            relative,
            &query,
            content_type,
            auth,
            body,
        ),
    }
}

fn allowed_origin(request: &tiny_http::Request) -> Option<String> {
    let origin = request
        .headers()
        .iter()
        .find(|h| h.field.equiv("Origin"))
        .map(|h| h.value.as_str())?;
    const ALLOWED: &[&str] = &[
        "http://tauri.localhost",
        "https://tauri.localhost",
        "tauri://localhost",
        "http://localhost:5173",
        "http://127.0.0.1:5173",
    ];
    ALLOWED.contains(&origin).then(|| origin.to_string())
}

fn to_tiny_response(resp: ApiResponse, request: &tiny_http::Request) -> Response<Cursor<Vec<u8>>> {
    let content_type =
        Header::from_bytes(&b"Content-Type"[..], resp.content_type.as_bytes()).unwrap();
    let mut response = Response::from_data(resp.body)
        .with_status_code(StatusCode(resp.status))
        .with_header(content_type);
    if let Some(origin) = allowed_origin(request) {
        response = response
            .with_header(
                Header::from_bytes(&b"Access-Control-Allow-Origin"[..], origin.as_bytes()).unwrap(),
            )
            .with_header(Header::from_bytes(&b"Vary"[..], &b"Origin"[..]).unwrap());
        if request.method().as_str() == "OPTIONS" {
            response = response
                .with_header(
                    Header::from_bytes(
                        &b"Access-Control-Allow-Methods"[..],
                        &b"GET, POST, PUT, PATCH, DELETE, OPTIONS"[..],
                    )
                    .unwrap(),
                )
                .with_header(
                    Header::from_bytes(
                        &b"Access-Control-Allow-Headers"[..],
                        &b"authorization, content-type, accept"[..],
                    )
                    .unwrap(),
                )
                .with_header(
                    Header::from_bytes(&b"Access-Control-Max-Age"[..], &b"600"[..]).unwrap(),
                );
        }
    }
    response
}

fn read_body(request: &mut tiny_http::Request) -> Result<Vec<u8>, String> {
    let len = request
        .headers()
        .iter()
        .find(|h| h.field.equiv("Content-Length"))
        .and_then(|h| h.value.as_str().parse::<usize>().ok())
        .unwrap_or(0);
    if len > MAX_BODY_BYTES {
        return Err("payload too large".into());
    }
    let mut buf = vec![0u8; len];
    let mut offset = 0;
    while offset < len {
        let read = request
            .as_reader()
            .read(&mut buf[offset..])
            .map_err(|e| e.to_string())?;
        if read == 0 {
            break;
        }
        offset += read;
    }
    buf.truncate(offset);
    Ok(buf)
}

pub fn start_isolated(db_path: &Path, media_dir: PathBuf) -> Result<ApiServer, String> {
    let conn = db::open_connection(db_path)?;
    let slot = ServerSlot::new();
    slot.resume(conn, media_dir)?;
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let server = Arc::new(Server::from_listener(listener, None).map_err(|e| e.to_string())?);
    let base = format!("http://127.0.0.1:{}", port);
    diagnostics::log("api", &format!("listening on {}", base));

    let thread_slot = Arc::clone(&slot);
    let thread_server = Arc::clone(&server);
    let thread = thread::spawn(move || {
        for mut request in thread_server.incoming_requests() {
            let started = Instant::now();
            let method = request.method().as_str().to_string();
            let url = request.url().to_string();
            let auth = request
                .headers()
                .iter()
                .find(|h| h.field.equiv("Authorization"))
                .map(|h| h.value.as_str().to_string());
            let content_type = request
                .headers()
                .iter()
                .find(|h| h.field.equiv("Content-Type"))
                .map(|h| h.value.as_str().to_string())
                .unwrap_or_default();
            let remote_ip = request
                .remote_addr()
                .map(|a| a.ip().to_string())
                .unwrap_or_default();
            let user_agent = request
                .headers()
                .iter()
                .find(|h| h.field.equiv("User-Agent"))
                .map(|h| h.value.as_str().to_string())
                .unwrap_or_default();

            let state = if method == "OPTIONS" {
                None
            } else {
                thread_slot.begin_request()
            };
            let response = match state.as_deref() {
                Some(state) => {
                    let body = read_body(&mut request).unwrap_or_default();
                    dispatch(
                        state,
                        &method,
                        &url,
                        &content_type,
                        auth.as_deref(),
                        &body,
                        &remote_ip,
                        &user_agent,
                    )
                }
                None if method == "OPTIONS" => ApiResponse {
                    status: 204,
                    content_type: "application/json",
                    body: Vec::new(),
                },
                None => error_response(503, "Database temporarily unavailable."),
            };
            let log_path = url.split('?').next().unwrap_or(&url).to_string();
            let status = response.status;
            let error = if status >= 400 {
                let text: String = String::from_utf8_lossy(&response.body)
                    .chars()
                    .take(400)
                    .collect();
                Some(text)
            } else {
                None
            };
            diagnostics::log_api(
                &method,
                &log_path,
                status,
                started.elapsed().as_millis(),
                error.as_deref(),
            );
            let response_to_send = to_tiny_response(response, &request);
            let _ = request.respond(response_to_send);
            thread_slot.end_request(state);
        }
    });

    Ok(ApiServer {
        slot,
        server,
        base,
        thread: Some(thread),
    })
}

pub fn start(db_path: &Path, media_dir: PathBuf) -> Result<String, String> {
    let server = start_isolated(db_path, media_dir)?;
    let base = server.base.clone();
    let mut guard = active_server_slot().lock().map_err(|e| e.to_string())?;
    *guard = Some(server);
    Ok(base)
}

pub fn suspend() -> Result<(), String> {
    let guard = active_server_slot().lock().map_err(|e| e.to_string())?;
    match guard.as_ref() {
        Some(server) => server.suspend(),
        None => headless_slot().suspend(),
    }
}

pub fn resume(conn: Connection, media_dir: PathBuf) -> Result<(), String> {
    let guard = active_server_slot().lock().map_err(|e| e.to_string())?;
    match guard.as_ref() {
        Some(server) => server.resume(conn, media_dir),
        None => headless_slot().resume(conn, media_dir),
    }
}

pub fn restore_database(
    db_path: &Path,
    media_dir: PathBuf,
    backup_dir: &Path,
    backup_path: &Path,
) -> Result<(), String> {
    let guard = active_server_slot().lock().map_err(|e| e.to_string())?;
    let slot = match guard.as_ref() {
        Some(server) => Arc::clone(&server.slot),
        None => Arc::clone(headless_slot()),
    };
    drop(guard);
    restore_database_with(&slot, db_path, media_dir, backup_dir, backup_path)
}

fn restore_database_with(
    slot: &ServerSlot,
    db_path: &Path,
    media_dir: PathBuf,
    backup_dir: &Path,
    backup_path: &Path,
) -> Result<(), String> {
    slot.suspend()?;
    let result = (|| {
        db::restore_db(backup_path, db_path, backup_dir)?;
        let conn = db::initialize(db_path, backup_dir)?;
        slot.resume(conn, media_dir.clone())
    })();
    if result.is_err() {
        if let Ok(conn) = db::open_connection(db_path) {
            let _ = slot.resume(conn, media_dir);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    #[test]
    fn validation_response_summarizes_messages_like_laravel() {
        let empty = validation_response(Map::new());
        assert_eq!(empty.status, 422);
        assert_eq!(empty.content_type, "application/json");
        assert_eq!(
            serde_json::from_slice::<Value>(&empty.body).unwrap()["message"],
            "The given data was invalid."
        );

        let mut single = Map::new();
        single.insert(
            "barcode".into(),
            json!(["The barcode has already been taken."]),
        );
        let single = validation_response(single);
        assert_eq!(
            serde_json::from_slice::<Value>(&single.body).unwrap()["message"],
            "The barcode has already been taken."
        );

        let mut two = Map::new();
        two.insert("name".into(), json!(["The name field is required."]));
        two.insert(
            "barcode".into(),
            json!(["The barcode field must be a string."]),
        );
        let two = validation_response(two);
        assert_eq!(
            serde_json::from_slice::<Value>(&two.body).unwrap()["message"],
            "The name field is required. (and 1 more error)"
        );

        let mut three = Map::new();
        three.insert("name".into(), json!(["The name field is required."]));
        three.insert(
            "barcode".into(),
            json!([
                "The barcode field must be a string.",
                "Another barcode error."
            ]),
        );
        let three = validation_response(three);
        assert_eq!(
            serde_json::from_slice::<Value>(&three.body).unwrap()["message"],
            "The name field is required. (and 2 more errors)"
        );
    }

    struct TestApp {
        dir: PathBuf,
        state: ApiState,
    }

    impl TestApp {
        fn new() -> Self {
            let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let dir = std::env::temp_dir().join(format!("mini-mart-pos-api-{}-{}", nanos, unique));
            let _ = fs::remove_dir_all(&dir);
            let db_path = dir.join("mini-mart-pos.sqlite");
            let media_dir = dir.join("media");
            db::initialize(&db_path, &dir.join("backups")).unwrap();
            let mut conn = db::open_connection(&db_path).unwrap();
            db::seed_demo_data(&mut conn).unwrap();
            fs::create_dir_all(&media_dir).unwrap();
            let conn = db::open_connection(&db_path).unwrap();
            Self {
                dir,
                state: ApiState {
                    conn: Mutex::new(conn),
                    media_dir,
                },
            }
        }

        fn call(&self, method: &str, path: &str, token: Option<&str>, body: Value) -> ApiResponse {
            let auth = token.map(|t| format!("Bearer {}", t));
            dispatch(
                &self.state,
                method,
                path,
                "application/json",
                auth.as_deref(),
                &serde_json::to_vec(&body).unwrap(),
                "127.0.0.1",
                "test-agent",
            )
        }

        fn login(&self, email: &str, password: &str) -> ApiResponse {
            self.call(
                "POST",
                "/api/v1/login",
                None,
                json!({ "email": email, "password": password }),
            )
        }
    }

    impl Drop for TestApp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    fn response_json(resp: &ApiResponse) -> Value {
        serde_json::from_slice(&resp.body).unwrap()
    }

    #[test]
    fn login_me_logout_match_laravel_contract() {
        let app = TestApp::new();
        let login = app.login("admin@gmail.com", "asdffdsa");
        assert_eq!(login.status, 200);
        let payload = response_json(&login);
        let token = payload["token"].as_str().unwrap().to_string();
        assert!(token.contains('|'));
        assert_eq!(payload["user"]["email"], "admin@gmail.com");
        assert_eq!(payload["user"]["permissions"].as_array().unwrap().len(), 8);

        let me = app.call("GET", "/api/v1/me", Some(&token), json!({}));
        assert_eq!(me.status, 200);
        assert_eq!(response_json(&me)["user"]["id"], payload["user"]["id"]);

        let conn = app.state.conn.lock().unwrap();
        let history: i64 = conn
            .query_row("SELECT COUNT(*) FROM login_histories", [], |r| r.get(0))
            .unwrap();
        assert_eq!(history, 1);
        drop(conn);

        let logout = app.call("POST", "/api/v1/logout", Some(&token), json!({}));
        assert_eq!(logout.status, 200);
        assert_eq!(response_json(&logout)["message"], "Logged out");

        let me_after = app.call("GET", "/api/v1/me", Some(&token), json!({}));
        assert_eq!(me_after.status, 401);
        assert_eq!(response_json(&me_after)["message"], "Unauthenticated.");
    }

    #[test]
    fn login_rejects_bad_credentials_and_disabled_accounts() {
        let app = TestApp::new();
        let bad_password = app.login("admin@gmail.com", "wrong");
        assert_eq!(bad_password.status, 422);
        assert_eq!(
            response_json(&bad_password)["errors"]["email"][0],
            "Invalid credentials."
        );

        let missing = app.call("POST", "/api/v1/login", None, json!({}));
        assert_eq!(missing.status, 422);
        assert!(response_json(&missing)["errors"]["email"].is_array());

        {
            let conn = app.state.conn.lock().unwrap();
            conn.execute(
                "UPDATE users SET is_active = 0 WHERE email = 'admin@gmail.com'",
                [],
            )
            .unwrap();
        }
        let disabled = app.login("admin@gmail.com", "asdffdsa");
        assert_eq!(disabled.status, 422);
        assert_eq!(
            response_json(&disabled)["errors"]["email"][0],
            "Account is disabled."
        );
    }

    #[test]
    fn protected_routes_require_token_and_permissions() {
        let app = TestApp::new();
        let no_auth = app.call("GET", "/api/v1/me", None, json!({}));
        assert_eq!(no_auth.status, 401);

        let token = response_json(&app.login("admin@gmail.com", "asdffdsa"))["token"]
            .as_str()
            .unwrap()
            .to_string();
        let perms = app.call("GET", "/api/v1/users/permissions", Some(&token), json!({}));
        assert_eq!(perms.status, 200);
        assert_eq!(response_json(&perms)["data"].as_array().unwrap().len(), 8);

        {
            let conn = app.state.conn.lock().unwrap();
            conn.execute("DELETE FROM permission_user", []).unwrap();
        }
        let denied = app.call("GET", "/api/v1/users/permissions", Some(&token), json!({}));
        assert_eq!(denied.status, 403);
    }

    #[test]
    fn storage_serves_local_media_and_blocks_traversal() {
        let app = TestApp::new();
        fs::write(app.state.media_dir.join("test.png"), b"pngbytes").unwrap();
        let ok = dispatch(
            &app.state,
            "GET",
            "/storage/test.png",
            "application/json",
            None,
            b"",
            "127.0.0.1",
            "test",
        );
        assert_eq!(ok.status, 200);
        assert_eq!(ok.content_type, "image/png");
        assert_eq!(ok.body, b"pngbytes");

        let blocked = dispatch(
            &app.state,
            "GET",
            "/storage/../mini-mart-pos.sqlite",
            "application/json",
            None,
            b"",
            "127.0.0.1",
            "test",
        );
        assert_eq!(blocked.status, 404);
    }

    #[test]
    fn loopback_only_and_http_restore_with_active_server() {
        use std::io::{Read, Write};
        use std::net::TcpStream;
        #[cfg(not(target_os = "macos"))]
        use std::net::{SocketAddr, UdpSocket};

        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("mini-mart-pos-loopback-{}-{}", nanos, unique));
        let _ = fs::remove_dir_all(&dir);
        let db_path = dir.join("mini-mart-pos.sqlite");
        let media_dir = dir.join("media");
        let backup_dir = dir.join("backups");
        fs::create_dir_all(&media_dir).unwrap();
        db::initialize(&db_path, &backup_dir).unwrap();
        {
            let mut conn = db::open_connection(&db_path).unwrap();
            db::seed_demo_data(&mut conn).unwrap();
        } // conn dropped here, releasing the database file before the server starts
        let server = start_isolated(&db_path, media_dir.clone()).unwrap();
        let base = server.base_url();
        assert!(base.starts_with("http://127.0.0.1:"));
        let port: u16 = base.rsplit(':').next().unwrap().parse().unwrap();

        let request = |method: &str, path: &str, body: &str, auth: Option<&str>| -> (u16, String) {
            let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let auth_header = auth
                .map(|a| format!("Authorization: Bearer {}\r\n", a))
                .unwrap_or_default();
            let req = format!(
                "{} {} HTTP/1.0\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n{}\r\n{}",
                method, path, port, body.len(), auth_header, body
            );
            stream.write_all(req.as_bytes()).unwrap();
            let mut resp = String::new();
            stream.read_to_string(&mut resp).unwrap();
            let status: u16 = resp.split_whitespace().nth(1).unwrap().parse().unwrap();
            let json = resp.split_once("\r\n\r\n").unwrap().1.to_string();
            (status, json)
        };

        let (status, body) = request(
            "POST",
            "/api/v1/login",
            r#"{"email":"admin@gmail.com","password":"asdffdsa"}"#,
            None,
        );
        assert_eq!(status, 200, "{}", body);
        let token = serde_json::from_str::<Value>(&body).unwrap()["token"]
            .as_str()
            .unwrap()
            .to_string();

        let preflight = |origin: &str| -> String {
            let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let req = format!(
                "OPTIONS /api/v1/login HTTP/1.0\r\nHost: 127.0.0.1:{}\r\nOrigin: {}\r\nAccess-Control-Request-Method: POST\r\nAccess-Control-Request-Headers: authorization,content-type\r\nConnection: close\r\n\r\n",
                port, origin
            );
            stream.write_all(req.as_bytes()).unwrap();
            let mut resp = String::new();
            stream.read_to_string(&mut resp).unwrap();
            resp.to_ascii_lowercase()
        };
        let allowed = preflight("http://tauri.localhost");
        assert!(
            allowed.starts_with("http/1.1 204") || allowed.starts_with("http/1.0 204"),
            "{}",
            allowed
        );
        assert!(
            allowed.contains("access-control-allow-origin: http://tauri.localhost"),
            "{}",
            allowed
        );
        assert!(
            allowed.contains("access-control-allow-headers:"),
            "{}",
            allowed
        );
        assert!(
            allowed.contains("access-control-allow-methods:"),
            "{}",
            allowed
        );
        let denied = preflight("https://untrusted.example");
        assert!(
            !denied.contains("access-control-allow-origin"),
            "{}",
            denied
        );

        #[cfg(not(target_os = "macos"))]
        if let Ok(local_ip) = UdpSocket::bind("0.0.0.0:0").and_then(|socket| {
            socket.connect("8.8.8.8:80")?;
            socket.local_addr()
        }) {
            if !local_ip.ip().is_loopback() {
                let lan_addr = SocketAddr::new(local_ip.ip(), port);
                assert!(
                    TcpStream::connect_timeout(&lan_addr, Duration::from_secs(1)).is_err(),
                    "loopback server must not be reachable on LAN address {}",
                    lan_addr
                );
            }
        }

        let (status, _) = request(
            "POST",
            "/api/v1/categories",
            r#"{"name":"Backup Cat"}"#,
            Some(&token),
        );
        assert_eq!(status, 201);
        let backup = db::backup_db(&db_path, &backup_dir, "regression").unwrap();
        let (status, _) = request(
            "POST",
            "/api/v1/categories",
            r#"{"name":"After Backup"}"#,
            Some(&token),
        );
        assert_eq!(status, 201);

        server
            .restore_database(&db_path, media_dir.clone(), &backup_dir, &backup)
            .unwrap();
        let (status, body) = request("GET", "/api/v1/categories?all=1", "", Some(&token));
        assert_eq!(status, 200, "{}", body);
        let parsed: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(parsed["data"].as_array().unwrap().len(), 5);
        assert!(!body.contains("After Backup"));
        assert!(fs::read_dir(&backup_dir).unwrap().any(|e| e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("before-restore")));
        server.suspend().unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn windows_restore_releases_database_file_lock() {
        use std::io::{Read, Write};
        use std::net::TcpStream;

        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "mini-mart-pos-windows-restore-{}-{}",
            nanos, unique
        ));
        let _ = fs::remove_dir_all(&dir);
        let db_path = dir.join("mini-mart-pos.sqlite");
        let media_dir = dir.join("media");
        let backup_dir = dir.join("backups");
        fs::create_dir_all(&media_dir).unwrap();
        db::initialize(&db_path, &backup_dir).unwrap();
        {
            let mut conn = db::open_connection(&db_path).unwrap();
            db::seed_demo_data(&mut conn).unwrap();
        }
        let server = start_isolated(&db_path, media_dir.clone()).unwrap();
        let port: u16 = server
            .base_url()
            .rsplit(':')
            .next()
            .unwrap()
            .parse()
            .unwrap();

        let request = |method: &str, path: &str, body: &str, auth: Option<&str>| -> (u16, String) {
            let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let auth_header = auth
                .map(|a| format!("Authorization: Bearer {}\r\n", a))
                .unwrap_or_default();
            let req = format!(
                "{} {} HTTP/1.0\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n{}\r\n{}",
                method, path, port, body.len(), auth_header, body
            );
            stream.write_all(req.as_bytes()).unwrap();
            let mut resp = String::new();
            stream.read_to_string(&mut resp).unwrap();
            let status: u16 = resp.split_whitespace().nth(1).unwrap().parse().unwrap();
            let json = resp.split_once("\r\n\r\n").unwrap().1.to_string();
            (status, json)
        };

        let (status, body) = request(
            "POST",
            "/api/v1/login",
            r#"{"email":"admin@gmail.com","password":"asdffdsa"}"#,
            None,
        );
        assert_eq!(status, 200, "{}", body);
        let token = serde_json::from_str::<Value>(&body).unwrap()["token"]
            .as_str()
            .unwrap()
            .to_string();

        server.suspend().unwrap();

        let backup = db::backup_db(&db_path, &backup_dir, "windows-restore").unwrap();

        server
            .restore_database(&db_path, media_dir.clone(), &backup_dir, &backup)
            .unwrap();

        let (status, body) = request("GET", "/api/v1/categories?all=1", "", Some(&token));
        assert_eq!(status, 200, "{}", body);
        let parsed: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(parsed["data"].as_array().unwrap().len(), 4);

        server.suspend().unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn isolated_servers_do_not_share_state_or_database_locks() {
        use std::io::{Read, Write};
        use std::net::TcpStream;

        let request = |port: u16, method: &str, path: &str, body: &str, auth: Option<&str>| {
            let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let auth_header = auth
                .map(|a| format!("Authorization: Bearer {}\r\n", a))
                .unwrap_or_default();
            let req = format!(
                "{} {} HTTP/1.0\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n{}\r\n{}",
                method, path, port, body.len(), auth_header, body
            );
            stream.write_all(req.as_bytes()).unwrap();
            let mut resp = String::new();
            stream.read_to_string(&mut resp).unwrap();
            let status: u16 = resp.split_whitespace().nth(1).unwrap().parse().unwrap();
            let json = resp.split_once("\r\n\r\n").unwrap().1.to_string();
            (status, json)
        };

        let mut dirs = Vec::new();
        let mut servers = Vec::new();
        for i in 0..2 {
            let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let dir = std::env::temp_dir()
                .join(format!("mini-mart-pos-isolated-{}-{}-{}", nanos, unique, i));
            let _ = fs::remove_dir_all(&dir);
            let db_path = dir.join("mini-mart-pos.sqlite");
            let media_dir = dir.join("media");
            let backup_dir = dir.join("backups");
            fs::create_dir_all(&media_dir).unwrap();
            db::initialize(&db_path, &backup_dir).unwrap();
            {
                let mut conn = db::open_connection(&db_path).unwrap();
                db::seed_demo_data(&mut conn).unwrap();
            }
            let server = start_isolated(&db_path, media_dir).unwrap();
            dirs.push((dir, db_path, backup_dir));
            servers.push(server);
        }

        let ports: Vec<u16> = servers
            .iter()
            .map(|s| s.base_url().rsplit(':').next().unwrap().parse().unwrap())
            .collect();
        assert_ne!(ports[0], ports[1]);

        let mut tokens = Vec::new();
        for &port in &ports {
            let (status, body) = request(
                port,
                "POST",
                "/api/v1/login",
                r#"{"email":"admin@gmail.com","password":"asdffdsa"}"#,
                None,
            );
            assert_eq!(status, 200, "{}", body);
            tokens.push(
                serde_json::from_str::<Value>(&body).unwrap()["token"]
                    .as_str()
                    .unwrap()
                    .to_string(),
            );
        }

        for (idx, &port) in ports.iter().enumerate() {
            let name = format!("Isolated Cat {}", idx);
            let body = format!("{{\"name\":\"{}\"}}", name);
            let (status, _) = request(
                port,
                "POST",
                "/api/v1/categories",
                &body,
                Some(&tokens[idx]),
            );
            assert_eq!(status, 201);
        }

        let backup = db::backup_db(&dirs[0].1, &dirs[0].2, "isolation").unwrap();
        for (idx, &port) in ports.iter().enumerate() {
            let body = format!("{{\"name\":\"After Backup {}\"}}", idx);
            let (status, _) = request(
                port,
                "POST",
                "/api/v1/categories",
                &body,
                Some(&tokens[idx]),
            );
            assert_eq!(status, 201);
        }

        servers[0]
            .restore_database(&dirs[0].1, dirs[0].0.join("media"), &dirs[0].2, &backup)
            .unwrap();

        for (idx, &port) in ports.iter().enumerate() {
            let (status, body) = request(
                port,
                "GET",
                "/api/v1/categories?all=1",
                "",
                Some(&tokens[idx]),
            );
            assert_eq!(status, 200, "{}", body);
            let parsed: Value = serde_json::from_str(&body).unwrap();
            let expected = if idx == 0 { 5 } else { 6 };
            assert_eq!(parsed["data"].as_array().unwrap().len(), expected);
            assert!(body.contains(&format!("Isolated Cat {}", idx)));
            if idx == 0 {
                assert!(!body.contains("After Backup 0"));
            } else {
                assert!(body.contains("After Backup 1"));
            }
        }

        for server in &servers {
            server.suspend().unwrap();
        }
        drop(servers);
        for (dir, _, _) in dirs {
            let _ = fs::remove_dir_all(&dir);
        }
    }
}

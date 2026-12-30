// OAuth 토큰 자동 갱신에 쓰는 공용 유틸리티: 폴링당 재시도 쿨다운, 자격 파일 원자적 쓰기.
use chrono::{DateTime, Utc};
use std::io;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

pub struct Cooldown(OnceLock<Mutex<Option<DateTime<Utc>>>>);

impl Cooldown {
    pub const fn new() -> Self {
        Self(OnceLock::new())
    }

    fn cell(&self) -> &Mutex<Option<DateTime<Utc>>> {
        self.0.get_or_init(|| Mutex::new(None))
    }

    fn locked(&self) -> std::sync::MutexGuard<'_, Option<DateTime<Utc>>> {
        self.cell().lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn active(&self) -> bool {
        matches!(*self.locked(), Some(until) if Utc::now() < until)
    }

    pub fn start(&self, minutes: i64) {
        *self.locked() = Some(Utc::now() + chrono::Duration::minutes(minutes));
    }

    pub fn clear(&self) {
        *self.locked() = None;
    }
}

// 공식 CLI(claude/codex)가 같은 파일을 동시에 쓸 가능성에 대비해, 임시 파일에 먼저 쓰고
// rename으로 교체한다 — 중간에 프로세스가 죽어도 자격 파일이 반쯤 쓰인 채로 손상되지 않는다.
pub fn atomic_write(path: &Path, contents: &str) -> io::Result<()> {
    let tmp = path.with_extension("tmp_refresh");
    std::fs::write(&tmp, contents)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

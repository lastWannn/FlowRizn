(function () {
    'use strict';

    window.__FLOWRUN_DESKTOP__ = true;

    const tauriCore = window.__TAURI__ && window.__TAURI__.core;
    const tauriEvent = window.__TAURI__ && window.__TAURI__.event;
    if (!tauriCore || !tauriEvent) {
        console.error('[FlowRizn Desktop] __TAURI__ global API is missing');
        return;
    }

    const { invoke } = tauriCore;
    const { listen } = tauriEvent;

    // -------------------------------------------------------------------------
    // Fetch shim: handle /api/* locally via Tauri commands (offline-only v1)
    // -------------------------------------------------------------------------
    const origFetch = window.fetch.bind(window);
    function jsonResponse(bodyStr, status = 200) {
        return new Response(bodyStr, {
            status,
            headers: { 'Content-Type': 'application/json; charset=utf-8' },
        });
    }

    window.fetch = async function desktopFetch(input, init) {
        try {
            const rawUrl = typeof input === 'string'
                ? input
                : (input && typeof input.url === 'string' ? input.url : '');
            const resolved = new URL(rawUrl, location.href);
            const path = resolved.pathname || '';
            if (path.startsWith('/api/')) {
                const method = String((init && init.method) || (input && input.method) || 'GET').toUpperCase();
                if (path === '/api/auth/config' && method === 'GET') {
                    return jsonResponse(JSON.stringify({
                        googleEnabled: false,
                        googleClientId: null,
                        oauthRedirectEnabled: false,
                        redirectUri: '',
                        localAuthEnabled: false,
                        emailResetEnabled: false,
                        inviteCodeRequired: false,
                    }));
                }
                if (path === '/api/auth/me' && method === 'GET') {
                    return jsonResponse(JSON.stringify({ authenticated: false }));
                }
                if (path === '/api/examples' && method === 'GET') {
                    const text = await invoke('examples_json');
                    return jsonResponse(text, 200);
                }
                if (path === '/api/programs' && method === 'GET') {
                    return jsonResponse(JSON.stringify({ programs: [], loginRequired: false }), 200);
                }
                return jsonResponse(JSON.stringify({
                    error: 'not_available_offline',
                    message: 'Fitur online tidak tersedia di aplikasi desktop',
                }), 404);
            }
        } catch (_) {
            // Fall through to original fetch on URL parse failure
        }
        return origFetch(input, init);
    };

    // -------------------------------------------------------------------------
    // Unsaved changes HTML <dialog> (Simpan / Jangan Simpan / Batal)
    // -------------------------------------------------------------------------
    let confirmDlg = null;
    function showUnsavedDialog() {
        return new Promise(resolve => {
            if (!confirmDlg) {
                confirmDlg = document.createElement('dialog');
                confirmDlg.className = 'flowrun-desktop-confirm';
                confirmDlg.style.cssText = [
                    'padding:0',
                    'border:1px solid #cbd5e1',
                    'border-radius:12px',
                    'box-shadow:0 20px 50px rgba(15,23,42,0.28)',
                    'max-width:420px',
                    'width:calc(100% - 32px)',
                    'font-family:system-ui,-apple-system,Segoe UI,sans-serif',
                    'background:#ffffff',
                    'color:#0f172a',
                ].join(';');
                document.body.appendChild(confirmDlg);
            }

            const isDark = document.documentElement.dataset.theme === 'dark';
            confirmDlg.style.background = isDark ? '#1e293b' : '#ffffff';
            confirmDlg.style.color = isDark ? '#f1f5f9' : '#0f172a';
            confirmDlg.style.borderColor = isDark ? '#334155' : '#cbd5e1';

            const subColor = isDark ? '#cbd5e1' : '#475569';
            const btnBg = isDark ? '#334155' : '#f1f5f9';
            const btnBorder = isDark ? '#475569' : '#cbd5e1';
            const btnColor = isDark ? '#f8fafc' : '#0f172a';

            confirmDlg.innerHTML = `
                <div style="padding:20px 22px 16px;">
                    <div style="font-size:16px;font-weight:700;margin-bottom:8px;">Perubahan belum disimpan</div>
                    <div style="font-size:13.5px;line-height:1.5;color:${subColor};">Simpan perubahan pada proyek ini?</div>
                </div>
                <div style="display:flex;justify-content:flex-end;gap:8px;padding:12px 22px 18px;border-top:1px solid ${btnBorder};">
                    <button type="button" data-choice="cancel" style="padding:7px 14px;border-radius:7px;border:1px solid ${btnBorder};background:${btnBg};color:${btnColor};cursor:pointer;font-size:13px;font-weight:500;">Batal</button>
                    <button type="button" data-choice="discard" style="padding:7px 14px;border-radius:7px;border:1px solid #ef4444;background:transparent;color:#ef4444;cursor:pointer;font-size:13px;font-weight:600;">Jangan Simpan</button>
                    <button type="button" data-choice="save" style="padding:7px 14px;border-radius:7px;border:1px solid #015692;background:#015692;color:#ffffff;cursor:pointer;font-size:13px;font-weight:600;">Simpan</button>
                </div>
            `;

            let settled = false;
            const finish = choice => {
                if (settled) return;
                settled = true;
                if (confirmDlg.open) confirmDlg.close();
                resolve(choice);
            };

            confirmDlg.oncancel = e => {
                e.preventDefault();
                finish('cancel');
            };
            confirmDlg.querySelectorAll('button[data-choice]').forEach(btn => {
                btn.onclick = () => finish(btn.dataset.choice);
            });
            confirmDlg.showModal();
            const saveBtn = confirmDlg.querySelector('button[data-choice="save"]');
            if (saveBtn) saveBtn.focus();
        });
    }

    async function confirmDiscard() {
        const ed = window.__flowrunEditor;
        if (!ed || !ed.isDirty()) return true;
        const choice = await showUnsavedDialog();
        if (choice === 'discard') return true;
        if (choice === 'save') {
            await ed.save(false);
            return !ed.isDirty();
        }
        return false;
    }

    // -------------------------------------------------------------------------
    // Desktop bridge API consumed by wasm_editor.html
    // -------------------------------------------------------------------------
    function basenameOf(p) {
        const s = String(p || '');
        const parts = s.split(/[\\/]/);
        return parts[parts.length - 1] || s;
    }

    window.__flowrunDesktop = {
        async saveBlob(blob, filename) {
            try {
                const buf = new Uint8Array(await blob.arrayBuffer());
                const savedPath = await invoke('save_export', buf, {
                    headers: { 'x-filename': encodeURIComponent(filename || 'export.bin') },
                });
                if (savedPath && window.__flowrunEditor && window.__flowrunEditor.toast) {
                    window.__flowrunEditor.toast('Disimpan: ' + basenameOf(savedPath), '#258139');
                }
                return savedPath;
            } catch (e) {
                if (window.__flowrunEditor && window.__flowrunEditor.toast) {
                    window.__flowrunEditor.toast('Gagal menyimpan ekspor: ' + (e && e.message ? e.message : e), '#d32f2f');
                }
                return null;
            }
        },

        saveProgram(contents, saveAs, suggestedName) {
            return invoke('save_program', { contents, saveAs: !!saveAs, suggestedName: suggestedName || 'flowrun-program' });
        },

        openProgramDialog() {
            return invoke('open_program_dialog');
        },

        openPath(path) {
            return invoke('open_path', { path });
        },

        recentFiles() {
            return invoke('recent_files');
        },

        removeRecent(path) {
            return invoke('remove_recent', { path });
        },

        documentReplaced(path, name) {
            return invoke('document_replaced', { path: path || null, name: name || '' }).catch(() => {});
        },

        documentState(dirty, name) {
            return invoke('document_state', { dirty: !!dirty, name: name || '' }).catch(() => {});
        },

        confirmDiscard,
    };

    // -------------------------------------------------------------------------
    // Native menu, single-instance open-path & close confirmation events
    // -------------------------------------------------------------------------
    const MENU_CLICK_SELECTORS = {
        undo: '.flowrun-btn-undo',
        redo: '.flowrun-btn-redo',
        run: '.flowrun-btn-run',
        step: '.flowrun-btn-run-step',
        stop: '.flowrun-btn-stop',
        stdlib: '.flowrun-btn-stdlib',
        theme: '.flowrun-btn-theme',
        zoom_fit: '.flowrun-zoom-pct',
    };

    listen('flowrun://menu', async event => {
        const id = event && event.payload;
        const ed = window.__flowrunEditor;
        if (!ed || !id) return;
        if (id === 'new') return ed.newProgram();
        if (id === 'open') return ed.open();
        if (id === 'save') return ed.save(false);
        if (id === 'save_as') return ed.save(true);
        if (id === 'export') return ed.openExport();
        if (id === 'recent_dialog' && ed.openRecent) return ed.openRecent();
        const sel = MENU_CLICK_SELECTORS[id];
        if (sel) {
            const btn = document.querySelector(sel);
            if (btn && !btn.disabled && !btn.classList.contains('flowrun--disabled')) {
                btn.click();
            }
        }
    });

    listen('flowrun://open-path', async event => {
        const path = event && event.payload;
        const ed = window.__flowrunEditor;
        if (!path || !ed) return;
        if (!(await confirmDiscard())) return;
        try {
            const res = await invoke('open_path', { path });
            ed.loadProgramJson(res.contents, res.path);
            ed.toast('Membuka: ' + basenameOf(res.path), '#258139');
        } catch (e) {
            ed.toast('Gagal membuka file: ' + (e && e.message ? e.message : e), '#d32f2f');
        }
    });

    listen('flowrun://close-requested', async () => {
        if (await confirmDiscard()) {
            await invoke('close_now');
        }
    });

    // -------------------------------------------------------------------------
    // External http(s) links open in system browser via tauri-plugin-opener
    // -------------------------------------------------------------------------
    document.addEventListener('click', e => {
        const link = e.target && e.target.closest && e.target.closest('a[href]');
        if (!link) return;
        const href = link.getAttribute('href') || '';
        if (/^https?:\/\//i.test(href)) {
            e.preventDefault();
            const openExternal = window.__TAURI__ && window.__TAURI__.opener && window.__TAURI__.opener.openUrl;
            if (typeof openExternal === 'function') {
                Promise.resolve(openExternal(href)).catch(() => {});
            } else {
                invoke('plugin:opener|open_url', { url: href }).catch(() => {});
            }
        }
    }, true);

    // -------------------------------------------------------------------------
    // External .flowrun/.json drag-and-drop (never interferes with internal palette DnD)
    // -------------------------------------------------------------------------
    function isDropFlowrunFile(e) {
        const files = e.dataTransfer && e.dataTransfer.files;
        if (!files || files.length === 0) return false;
        const name = String(files[0].name || '').toLowerCase();
        return name.endsWith('.flowrun') || name.endsWith('.json');
    }

    window.addEventListener('dragover', e => {
        if (e.dataTransfer && e.dataTransfer.types && Array.from(e.dataTransfer.types).includes('Files')) {
            if (isDropFlowrunFile(e)) {
                e.preventDefault();
                e.dataTransfer.dropEffect = 'copy';
            }
        }
    });

    window.addEventListener('drop', async e => {
        if (!isDropFlowrunFile(e)) return;
        e.preventDefault();
        const ed = window.__flowrunEditor;
        if (!ed) return;
        if (!(await confirmDiscard())) return;
        try {
            const file = e.dataTransfer.files[0];
            const text = await file.text();
            ed.loadProgramJson(text, null);
            ed.toast('Membuka: ' + file.name, '#258139');
        } catch (err) {
            ed.toast('Gagal membuka file: ' + (err && err.message ? err.message : err), '#d32f2f');
        }
    });

    // -------------------------------------------------------------------------
    // Automated selftest runner (--selftest <out.json>)
    // -------------------------------------------------------------------------
    function sleep(ms) {
        return new Promise(r => setTimeout(r, ms));
    }

    async function runSelftest() {
        const checks = [];
        let overallOk = true;
        const record = (name, ok, detail) => {
            checks.push({ name, ok: !!ok, detail: String(detail || '') });
            if (!ok) overallOk = false;
            return !!ok;
        };

        try {
            // Check 1: boot + Tauri + editor globals
            const c1 = window.__boot === 'ok' && !!window.__TAURI__ && !!window.__flowrunEditor;
            if (!record('boot_and_globals', c1, `boot=${window.__boot}, tauri=${!!window.__TAURI__}, editor=${!!window.__flowrunEditor}`)) {
                throw new Error('boot_and_globals failed');
            }

            // Check 2: branding title
            const titleNow = String(document.title || '');
            if (!record('branding', titleNow === 'FlowRizn', `title=${titleNow}`)) {
                throw new Error('branding failed');
            }

            // Check 2: diagram rendered >= 2 SVG nodes
            let nodeCount = 0;
            for (let i = 0; i < 40; i++) {
                nodeCount = document.querySelectorAll('.flowrun-draw svg g.node').length;
                if (nodeCount >= 2) break;
                await sleep(100);
            }
            if (!record('diagram_nodes', nodeCount >= 2, `nodes=${nodeCount}`)) {
                throw new Error('diagram_nodes failed');
            }

            // Check 3: fetch('./api/examples') returns 11 examples including recursion
            const exRes = await fetch('./api/examples');
            const exJson = await exRes.json();
            const list = (exJson && exJson.examples) || [];
            const rec = list.find(e => e.slug === 'recursion');
            if (!record('api_examples', list.length === 11 && !!rec, `count=${list.length}, has_recursion=${!!rec}`)) {
                throw new Error('api_examples failed');
            }

            // Check 4: load recursion template, run it, verify scalar & array-return outputs
            window.__flowrunEditor.loadProgramJson(JSON.stringify(rec.program), null);
            await sleep(800);
            const runBtn = document.querySelector('.flowrun-btn-run');
            if (!runBtn) throw new Error('missing .flowrun-btn-run');
            runBtn.click();

            let runtimeOut = '';
            const deadline = Date.now() + 60000;
            while (Date.now() < deadline) {
                runtimeOut = (document.querySelector('.flowrun-output-runtime') || {}).textContent || '';
                if (runtimeOut.includes('[Selesai')) break;
                await sleep(150);
            }
            const hasScalar = runtimeOut.includes('5! = 120');
            const hasArr = runtimeOut.includes('Deret rekursif: [10, 20, 30, 40]');
            if (!record('run_recursion_template', hasScalar && hasArr, runtimeOut.slice(0, 200))) {
                throw new Error('run_recursion_template failed');
            }

            // Check 5: Rust atomic file IO round-trip
            const payload = '{"x":1}';
            const ioBack = await invoke('selftest_io', { contents: payload });
            if (!record('selftest_io', ioBack === payload, `returned=${ioBack}`)) {
                throw new Error('selftest_io failed');
            }

            // Check 6: online-only route returns 404 offline error
            const delRes = await fetch('./api/programs/abc', { method: 'DELETE' });
            if (!record('offline_404', delRes.status === 404, `status=${delRes.status}`)) {
                throw new Error('offline_404 failed');
            }
        } catch (err) {
            overallOk = false;
            if (!checks.length || checks[checks.length - 1].ok) {
                checks.push({ name: 'exception', ok: false, detail: String(err && err.stack ? err.stack : err) });
            }
        }

        await invoke('selftest_report', {
            report: {
                ok: overallOk,
                checks,
                userAgent: navigator.userAgent,
            },
        });
    }

    // -------------------------------------------------------------------------
    // Startup polling: wait for window.__boot === 'ok' (up to 30s)
    // -------------------------------------------------------------------------
    (async function waitForBoot() {
        const start = Date.now();
        while (Date.now() - start < 30000) {
            if (window.__boot === 'ok') break;
            if (typeof window.__boot === 'string' && window.__boot.startsWith('err:')) break;
            await sleep(100);
        }

        if (window.__boot === 'ok' && window.__flowrunEditor) {
            try {
                const pending = await invoke('take_pending_open');
                if (pending && pending.contents) {
                    window.__flowrunEditor.loadProgramJson(pending.contents, pending.path);
                }
            } catch (e) {
                window.__flowrunEditor.toast('Gagal membuka file awal: ' + (e && e.message ? e.message : e), '#d32f2f');
            }
        }

        if (window.__FLOWRUN_SELFTEST__) {
            await runSelftest();
        }
    })();
})();

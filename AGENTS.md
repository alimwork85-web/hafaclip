# hafaclip

مدير حافظة لـWindows. مستودع عام. Tauri 2 وRust وReact (JSX).

## الأوامر
- تشغيل: `npm start`
- اختبارات: `npm test` و`npm run test:rust`
- بناء: `npm run dist`

## أين كل شيء
- `src-tauri/src/`: `lib.rs`، `clipboard.rs`، `store.rs`، `history.rs`، `drag.rs`، `ocr.rs`، `backup.rs`، `win_utils.rs`، `tray.rs`، `win_v.rs`
- `src/renderer/src/`: `App.jsx`، `ItemCard.jsx`، `SettingsPanel.jsx`، `styles.css`
- `src/renderer/src/i18n.js`: نصوص الواجهة
- `scripts/device_test.py`: اختبار الجهاز، يعمل في GitHub Actions
- `PLAN.md`: بعضه يصف نسخة Electron القديمة

## لا تخالفه
- كل نص جديد يُكتب بالإنجليزية والعربية في `i18n.js`.
- لا تغيّر المعرّف `local.edge-clipboard`.
- لا push ولا إصدار دون طلب.

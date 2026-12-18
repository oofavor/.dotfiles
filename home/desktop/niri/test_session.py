import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import session


class Sessions(unittest.TestCase):
    def test_preset_filters_unknown_commands_and_empty_snapshots(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(session, 'ROOT', Path(tmp)):
            path = Path(tmp) / 'last.json'
            self.assertTrue(session.save(path, session.DEFAULT))
            self.assertFalse(session.save(path, {'apps': {}}))
            self.assertEqual(session.load(path), session.DEFAULT)
            path.write_text(json.dumps({'apps': {'unknown': 'web', 'Throne': 'unknown'}}))
            self.assertIsNone(session.load(path))
            path.write_text('{')
            self.assertIsNone(session.load(path))

    @patch('session.sp.Popen')
    @patch('session.time.sleep')
    @patch('session.windows')
    @patch('session.niri')
    def test_restore_reuses_and_focuses_existing_window(self, niri, windows, sleep, launch):
        niri.return_value = '[{"id": 1, "name": "web"}]'
        existing = {'Throne': {'id': 42, 'workspace_id': 1}}
        windows.side_effect = [existing, {**existing, 'zen-twilight': {'id': 43, 'workspace_id': 1}}]
        missing = session.restore({'apps': {'Throne': 'misc', 'zen-twilight': 'web'},
                                   'focus': 'Throne', 'slot': 'misc'})
        self.assertEqual(missing, 0)
        launch.assert_called_once_with(['zen-twilight'], start_new_session=True)
        niri.assert_any_call('action', 'move-window-to-workspace', '--window-id', '42', '--focus', 'false', 'misc')
        niri.assert_called_with('action', 'focus-window', '--id', '42')

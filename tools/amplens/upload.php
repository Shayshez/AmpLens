<?php
// Receives recordings from the test pages and stores them in logs/ (not web-readable).

// Your email address, to get each new recording by email (leave empty for no emails).
$NOTIFY_EMAIL = '';
header('Content-Type: application/json; charset=utf-8');
header('X-Content-Type-Options: nosniff');
header('Cache-Control: no-store');

function fail($code, $msg) {
    http_response_code($code);
    echo json_encode(['ok' => false, 'error' => $msg]);
    exit;
}

if (($_SERVER['REQUEST_METHOD'] ?? '') !== 'POST') fail(405, 'POST only');

$MAX_BYTES = 3 * 1024 * 1024;   // one recording
$MAX_FILES = 500;               // total kept on the server
$MAX_PER_HOUR = 20;             // per visitor

$raw = file_get_contents('php://input', false, null, 0, $MAX_BYTES + 1);
if ($raw === false || $raw === '') fail(400, 'empty');
if (strlen($raw) > $MAX_BYTES) fail(413, 'recording too large');

$data = json_decode($raw, true);
if (!is_array($data) || !isset($data['log']) || !is_string($data['log'])) fail(400, 'bad request');
$log = $data['log'];
if (strncmp($log, '# ', 2) !== 0) fail(400, 'not a recording');

$kind = in_array($data['kind'] ?? '', ['am4', 'fm3', 'axe3'], true) ? $data['kind'] : 'other';
$name = is_string($data['name'] ?? null) ? $data['name'] : '';
$name = trim(preg_replace('/[^\p{L}\p{N} _.\-@]/u', '', $name));
$name = function_exists('mb_substr') ? mb_substr($name, 0, 60) : substr($name, 0, 60);

$dir = __DIR__ . '/logs';
if (!is_dir($dir) && !mkdir($dir, 0750, true)) fail(500, 'storage unavailable');

// Light rate limit, keyed by a hash of the visitor's address (the address itself isn't stored).
$rateDir = $dir . '/.rate';
if (!is_dir($rateDir)) @mkdir($rateDir, 0750, true);
$rateFile = $rateDir . '/' . hash('sha256', ($_SERVER['REMOTE_ADDR'] ?? '') . __FILE__);
$times = array_filter(array_map('intval', @file($rateFile, FILE_IGNORE_NEW_LINES) ?: []), fn($t) => $t > time() - 3600);
if (count($times) >= $MAX_PER_HOUR) fail(429, 'too many recordings, try again later');
$times[] = time();
@file_put_contents($rateFile, implode("\n", $times), LOCK_EX);

if (count(glob($dir . '/*.txt')) >= $MAX_FILES) fail(507, 'storage full');

$id = date('Ymd-His') . '-' . $kind . '-' . bin2hex(random_bytes(3));
$head = "# Received " . gmdate('c') . "\n# Kind: $kind\n# Sender: " . ($name !== '' ? $name : '(not given)') . "\n";
if (file_put_contents("$dir/$id.txt", $head . $log, LOCK_EX) === false) fail(500, 'could not save');

// Email the recording as an attachment.
if ($NOTIFY_EMAIL !== '' && function_exists('mail')) {
    $system = preg_match('/^# System: (.+)$/m', $log, $m) ? trim($m[1]) : 'unknown';
    $host = preg_replace('/[^a-z0-9.\-]/i', '', explode(':', $_SERVER['HTTP_HOST'] ?? 'localhost')[0]);
    $boundary = 'amplens-' . bin2hex(random_bytes(8));
    $label = ['am4' => 'AM4', 'fm3' => 'FM3', 'axe3' => 'Axe-Fx III'][$kind] ?? $kind;
    $subject = "AmpLens: new $label recording" . ($name !== '' ? " from $name" : '');
    $body = "--$boundary\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n"
        . "Unit: $label\r\nSender: " . ($name !== '' ? $name : '(not given)') . "\r\nSystem: $system\r\n"
        . "Size: " . strlen($log) . " bytes\r\nSaved on the server as amplens/logs/$id.txt\r\n\r\n"
        . "--$boundary\r\nContent-Type: text/plain; charset=utf-8; name=\"$id.txt\"\r\n"
        . "Content-Disposition: attachment; filename=\"$id.txt\"\r\nContent-Transfer-Encoding: base64\r\n\r\n"
        . chunk_split(base64_encode($head . $log)) . "--$boundary--\r\n";
    $headers = "From: AmpLens <noreply@$host>\r\nMIME-Version: 1.0\r\n"
        . "Content-Type: multipart/mixed; boundary=\"$boundary\"";
    @mail($NOTIFY_EMAIL, $subject, $body, $headers);
}

echo json_encode(['ok' => true, 'id' => $id]);

<?php
/**
 * Tests for the connector's security-critical logic, with no dependencies:
 *
 *   php connector-plugin/tests/run.php
 *
 * Covers the canonical string and signatures (against the vectors shared with the Rust
 * app), timestamp and nonce rules, pairing limits, and backup file-name checks.
 *
 * @package FleetPress_Connector
 */

// phpcs:disable -- A plain test script.
require __DIR__ . '/bootstrap.php';

$fp_failures = 0;
$fp_checks   = 0;
function check( $label, $condition ) {
	global $fp_failures, $fp_checks;
	++$fp_checks;
	if ( ! $condition ) {
		++$fp_failures;
		echo "  FAIL  $label\n";
	}
}
function section( $title ) { echo "$title\n"; }

// --------------------------------------------------------------------------- signing
section( 'Signing matches the shared test vectors' );
$vectors = json_decode( file_get_contents( dirname( __DIR__, 2 ) . '/dev/fixtures/signing-vectors.json' ), true );
check( 'at least five vectors', count( $vectors['cases'] ) >= 5 );
foreach ( $vectors['cases'] as $case ) {
	// Repeated names (a=1&a=2) are given to PHP as a list of pairs here; the plugin itself
	// receives a map from WordPress, so that case is checked through canonical_query below.
	$pairs     = $case['query'];
	$has_dupes = count( $pairs ) !== count( array_unique( array_column( $pairs, 0 ) ) );
	if ( ! $has_dupes ) {
		$query     = array_column( $pairs, 1, 0 );
		$canonical = FleetPress_Auth::canonical_string( $case['method'], $case['route'], $query, $case['timestamp'], $case['nonce'], $case['body'] );
		check( 'canonical string: ' . $case['name'], $canonical === $case['canonical'] );
	}
	check( 'signature verifies: ' . $case['name'], FleetPress_Auth::signature_is_valid( $case['canonical'], $case['signature'], $vectors['public_key'] ) );
	check( 'changed text is rejected: ' . $case['name'], ! FleetPress_Auth::signature_is_valid( $case['canonical'] . 'x', $case['signature'], $vectors['public_key'] ) );
}
check( 'query is sorted by name and encoded like the app', 'a=%C3%A9%26%3D&activate=1&b=2&operation_id=op-0001%20x' === FleetPress_Auth::canonical_query( array( 'operation_id' => 'op-0001 x', 'b' => '2', 'activate' => '1', 'a' => 'é&=' ) ) );
check( 'non-scalar query values are not signed', 'a=1' === FleetPress_Auth::canonical_query( array( 'a' => '1', 'list' => array( 'x' ) ) ) );
check( 'a signature made for another key is rejected', ! FleetPress_Auth::signature_is_valid( $vectors['cases'][0]['canonical'], $vectors['cases'][0]['signature'], base64_encode( str_repeat( "\x01", 32 ) ) ) );
foreach ( array( '', 'not base64', base64_encode( 'short' ) ) as $bad ) {
	check( 'malformed signature is rejected, not an error', ! FleetPress_Auth::signature_is_valid( 'x', $bad, $vectors['public_key'] ) );
}

// ------------------------------------------------------------------------ timestamps
section( 'Timestamps' );
$now = 1796000000;
check( 'now is fresh', FleetPress_Auth::timestamp_is_fresh( (string) $now, $now ) );
check( '300 seconds old is still fresh', FleetPress_Auth::timestamp_is_fresh( (string) ( $now - 300 ), $now ) );
check( '301 seconds old is stale', ! FleetPress_Auth::timestamp_is_fresh( (string) ( $now - 301 ), $now ) );
check( '301 seconds ahead is stale', ! FleetPress_Auth::timestamp_is_fresh( (string) ( $now + 301 ), $now ) );
foreach ( array( '', 'abc', '-5', '1e9', '17960000000000' ) as $bad ) {
	check( "malformed timestamp is stale: '$bad'", ! FleetPress_Auth::timestamp_is_fresh( $bad, $now ) );
}

// ---------------------------------------------------------------------------- nonces
section( 'Nonces' );
check( 'a new nonce is accepted', FleetPress_Auth::claim_nonce( 'AAECAwQFBgcICQoLDA0ODw' ) );
check( 'the same nonce again is a replay', ! FleetPress_Auth::claim_nonce( 'AAECAwQFBgcICQoLDA0ODw' ) );
check( 'another nonce is accepted', FleetPress_Auth::claim_nonce( 'EBESExQVFhcYGRobHB0eHw' ) );
foreach ( array( '', 'short', "has space in it xxxxxxxxx", str_repeat( 'a', 65 ), "quote'xxxxxxxxxxxxxxxxx" ) as $bad ) {
	check( 'malformed nonce is rejected', ! FleetPress_Auth::claim_nonce( $bad ) );
}

// ------------------------------------------------------------------- full verification
section( 'Verifying a whole request' );
$keypair = sodium_crypto_sign_seed_keypair( base64_decode( $vectors['seed'] ) );
$secret  = sodium_crypto_sign_secretkey( $keypair );
FleetPress_Store::save_keys( array( 'key1' => array( 'public_key' => $vectors['public_key'], 'label' => 'Test', 'user_id' => 7, 'created' => 0, 'last_used' => 0 ) ) );
$request = static function ( $overrides = array() ) use ( $secret ) {
	static $counter = 0;
	$r = array_merge(
		array( 'method' => 'POST', 'route' => '/fleetpress/v1/update/plugin', 'query' => array(), 'body' => '{"slug":"akismet"}', 'key_id' => 'key1', 'timestamp' => (string) time(), 'nonce' => 'nonce-' . str_pad( (string) ++$counter, 16, '0', STR_PAD_LEFT ) ),
		$overrides
	);
	$signed_body  = isset( $overrides['signed_body'] ) ? $overrides['signed_body'] : $r['body'];
	$r['headers'] = array(
		'x-fp-key-id'    => $r['key_id'],
		'x-fp-timestamp' => $r['timestamp'],
		'x-fp-nonce'     => $r['nonce'],
		'x-fp-signature' => base64_encode( sodium_crypto_sign_detached( FleetPress_Auth::canonical_string( $r['method'], $r['route'], $r['query'], $r['timestamp'], $r['nonce'], $signed_body ), $secret ) ),
	);
	return $r;
};
$verify = static function ( $r ) { return FleetPress_Auth::verify( $r['method'], $r['route'], $r['query'], $r['body'], $r['headers'] ); };

$good = $request();
$first = $verify( $good );
check( 'a correctly signed request is accepted', true === $first['ok'] && 'key1' === $first['key_id'] );
$replay = $verify( $good );
check( 'the very same request again is rejected as a replay', false === $replay['ok'] && 'replayed_nonce' === $replay['reason'] );
$tampered = $verify( $request( array( 'body' => '{"slug":"evil"}', 'signed_body' => '{"slug":"akismet"}' ) ) );
check( 'a changed body is rejected', false === $tampered['ok'] && 'bad_signature' === $tampered['reason'] );
$old = $verify( $request( array( 'timestamp' => (string) ( time() - 301 ) ) ) );
check( 'an old timestamp is rejected', false === $old['ok'] && 'stale_timestamp' === $old['reason'] );
$unknown = $verify( $request( array( 'key_id' => 'nobody' ) ) );
check( 'an unknown key is rejected', false === $unknown['ok'] && 'unknown_key' === $unknown['reason'] );
$other_route = $request();
$other_route['route'] = '/fleetpress/v1/update/core';
check( 'a signature for one route does not work on another', false === $verify( $other_route )['ok'] );
$other_method = $request();
$other_method['method'] = 'GET';
check( 'a signature for one method does not work with another', false === $verify( $other_method )['ok'] );
$extra_query = $request();
$extra_query['query'] = array( 'activate' => '1' );
check( 'adding a query parameter breaks the signature', false === $verify( $extra_query )['ok'] );
$nonce_count = count( $GLOBALS['wpdb']->rows );
$verify( $request( array( 'body' => 'x', 'signed_body' => 'y' ) ) );
check( 'a request with a bad signature does not use up a nonce slot', count( $GLOBALS['wpdb']->rows ) === $nonce_count );
check( 'missing headers are rejected', false === FleetPress_Auth::verify( 'GET', '/fleetpress/v1/info', array(), '', array() )['ok'] );

// --------------------------------------------------------------------------- transport
section( 'Transport' );
foreach ( array( 'localhost', '127.0.0.1', '::1', 'dev.localhost', 'LOCALHOST' ) as $host ) {
	check( "$host counts as this computer", FleetPress_Auth::is_local_host( $host ) );
}
foreach ( array( 'example.com', 'localhost.example.com', 'notlocalhost', '192.168.1.5' ) as $host ) {
	check( "$host does not count as this computer", ! FleetPress_Auth::is_local_host( $host ) );
}
$GLOBALS['fp_is_ssl'] = false;
$_SERVER['HTTP_HOST'] = 'example.com';
check( 'plain http to a remote host is refused', ! FleetPress_Auth::transport_is_acceptable() );
$_SERVER['HTTP_HOST'] = 'localhost:8082';
check( 'plain http to this computer is allowed', FleetPress_Auth::transport_is_acceptable() );
$GLOBALS['fp_is_ssl'] = true;
$_SERVER['HTTP_HOST'] = 'example.com';
check( 'https is allowed', FleetPress_Auth::transport_is_acceptable() );

// ----------------------------------------------------------------------------- pairing
section( 'Pairing' );
$GLOBALS['fp_users'][7] = array( 'update_plugins' );
$public                 = base64_encode( sodium_crypto_sign_publickey( sodium_crypto_sign_keypair() ) );
$code                   = FleetPress_Pairing::create_code( 7 );
check( 'a code has 8 unambiguous characters', 1 === preg_match( '/^[ABCDEFGHJKMNPQRSTUVWXYZ23456789]{8}$/', $code ) );
check( 'only a hash of the code is stored', false === strpos( serialize( $GLOBALS['fp_options'] ), $code ) );
check( 'typing style does not matter', FleetPress_Pairing::hash( strtolower( substr( $code, 0, 4 ) ) . '-' . substr( $code, 4 ) . ' ' ) === FleetPress_Pairing::hash( $code ) );

$wrong = FleetPress_Pairing::pair( 'WRONGCDE', $public, 'App', '10.0.0.1' );
check( 'a wrong code is refused', is_wp_error( $wrong ) && 'fleetpress_pairing_failed' === $wrong->get_error_code() );
$bad_key = FleetPress_Pairing::pair( $code, 'not-a-key', 'App', '10.0.0.2' );
check( 'a malformed public key is refused', is_wp_error( $bad_key ) && 'fleetpress_invalid_key' === $bad_key->get_error_code() );
$paired = FleetPress_Pairing::pair( strtolower( $code ), $public, '  My <b>Laptop</b>  ', '10.0.0.3' );
check( 'the right code pairs the app', is_array( $paired ) && isset( $paired['key_id'], $paired['site_id'] ) );
$keys = FleetPress_Store::keys();
check( 'the public key is stored with a clean label', isset( $keys[ $paired['key_id'] ] ) && $public === $keys[ $paired['key_id'] ]['public_key'] && 'My Laptop' === $keys[ $paired['key_id'] ]['label'] );
$again = FleetPress_Pairing::pair( $code, $public, 'App', '10.0.0.4' );
check( 'a code works only once', is_wp_error( $again ) && 'fleetpress_pairing_failed' === $again->get_error_code() );

$code = FleetPress_Pairing::create_code( 7 );
$GLOBALS['fp_options'][ FleetPress_Store::OPTION_PAIRING ]['expires'] = time() - 1;
$expired = FleetPress_Pairing::pair( $code, $public, 'App', '10.0.0.5' );
check( 'an expired code is refused', is_wp_error( $expired ) && 'fleetpress_pairing_failed' === $expired->get_error_code() );

$code = FleetPress_Pairing::create_code( 7 );
for ( $i = 1; $i <= 5; $i++ ) {
	$attempt = FleetPress_Pairing::pair( 'WRONGCDE', $public, 'App', '10.9.9.9' );
	check( "attempt $i from one address gets an answer", is_wp_error( $attempt ) && 'fleetpress_pairing_failed' === $attempt->get_error_code() );
}
$limited = FleetPress_Pairing::pair( $code, $public, 'App', '10.9.9.9' );
check( 'the sixth attempt is rate-limited, even with the right code', is_wp_error( $limited ) && 'fleetpress_rate_limited' === $limited->get_error_code() );
check( 'another address is not affected', is_array( FleetPress_Pairing::pair( $code, $public, 'App', '10.9.9.10' ) ) );

$code                   = FleetPress_Pairing::create_code( 8 );
$GLOBALS['fp_users'][8] = array( 'read' );
$demoted                = FleetPress_Pairing::pair( $code, $public, 'App', '10.0.0.6' );
check( 'a code from a user who may no longer update is refused', is_wp_error( $demoted ) );

$GLOBALS['fp_is_ssl'] = false;
$_SERVER['HTTP_HOST'] = 'example.com';
$code                 = FleetPress_Pairing::create_code( 7 );
$insecure             = FleetPress_Pairing::pair( $code, $public, 'App', '10.0.0.7' );
check( 'pairing over plain http is refused', is_wp_error( $insecure ) && 'fleetpress_https_required' === $insecure->get_error_code() );
$GLOBALS['fp_is_ssl'] = true;

check( 'revoking removes the key', FleetPress_Pairing::revoke( $paired['key_id'] ) && ! isset( FleetPress_Store::keys()[ $paired['key_id'] ] ) );
check( 'revoking an unknown key reports false', ! FleetPress_Pairing::revoke( 'nobody' ) );

// ------------------------------------------------------------------------ backup names
section( 'Backup file names' );
$name = FleetPress_Backups::make_name( 'plugin', 'contact-form-7', '5.9.8' );
check( 'a made name parses back', array( 'kind' => 'plugin', 'target' => 'contact-form-7', 'version' => '5.9.8' ) === FleetPress_Backups::parse_name( $name ) );
check( 'a database name parses back', 'db' === FleetPress_Backups::parse_name( FleetPress_Backups::make_name( 'db', '', '6.8.3' ) )['kind'] );
check( 'an odd version cannot break the name', null !== FleetPress_Backups::parse_name( FleetPress_Backups::make_name( 'plugin', 'x', '1.0@beta/../y z' ) ) );
foreach ( array(
	'', 'notes.txt', '../../wp-config.php', 'plugin@akismet@5.5.zip',
	'plugin@../../etc@1@20261130T101500123Z.zip', 'plugin@Akismet@1@20261130T101500123Z.zip',
	'plugin@akismet@1@20261130T101500123Z.sql.gz', 'db@-@1@20261130T101500123Z.zip',
	'db@akismet@1@20261130T101500123Z.sql.gz', 'virus@akismet@1@20261130T101500123Z.zip',
	'plugin@akismet@1@20261130T101500123Z.zip/../x', 'plugin@..@1@20261130T101500123Z.zip',
) as $bad ) {
	check( "rejects '$bad'", null === FleetPress_Backups::parse_name( $bad ) );
}
foreach ( array( 'akismet', 'contact-form-7', 'my_plugin.v2' ) as $slug ) {
	check( "'$slug' is a slug", FleetPress_Backups::is_slug( $slug ) );
}
foreach ( array( '', '.', '..', 'a/b', 'UPPER', 'a b', '; rm -rf /', '$(id)', "a\nb", 12, '--all', '-x' ) as $bad ) {
	check( 'rejects a bad slug', ! FleetPress_Backups::is_slug( $bad ) );
}

// A pairing code waits in the database only in encrypted form.
$sealed = FleetPress_Pairing::seal_code( 'K7M2Q9XD', 'salt-from-wp-config' );
check( 'a sealed code does not contain the code', false === strpos( $sealed, 'K7M2Q9XD' ) && false === strpos( base64_decode( $sealed ), 'K7M2Q9XD' ) );
check( 'a sealed code opens with the same secret', 'K7M2Q9XD' === FleetPress_Pairing::open_code( $sealed, 'salt-from-wp-config' ) );
check( 'a sealed code does not open with another secret', null === FleetPress_Pairing::open_code( $sealed, 'another-salt' ) );
check( 'anything else does not open', null === FleetPress_Pairing::open_code( 'K7M2Q9XD', 'salt-from-wp-config' ) && null === FleetPress_Pairing::open_code( false, 'x' ) );

// A plugin zip's install folder is its single top-level folder.
$fp_zip = tempnam( sys_get_temp_dir(), 'fpzip' );
$fp_archive = new ZipArchive();
$fp_archive->open( $fp_zip, ZipArchive::OVERWRITE );
$fp_archive->addFromString( 'my-plugin/my-plugin.php', '<?php' );
$fp_archive->addFromString( 'my-plugin/readme.txt', 'x' );
$fp_archive->close();
check( 'finds the folder a plugin zip installs into', 'my-plugin' === FleetPress_Updater::zip_plugin_folder( $fp_zip ) );
$fp_archive->open( $fp_zip, ZipArchive::OVERWRITE );
$fp_archive->addFromString( 'one/a.php', '<?php' );
$fp_archive->addFromString( 'two/b.php', '<?php' );
$fp_archive->close();
check( 'no single folder, no answer', null === FleetPress_Updater::zip_plugin_folder( $fp_zip ) );
unlink( $fp_zip );

// AI file access: the same path rules as the app (Rust ai::paths).
foreach ( array( 'wp-content/themes/t/style.css', 'index.php', 'a/./b.js' ) as $fp_ok ) {
	check( "path allowed: $fp_ok", null !== FleetPress_Files::check_path( $fp_ok ) );
}
check( 'path normalised', 'a/b.js' === FleetPress_Files::check_path( 'a/./b.js' ) );
foreach ( array( '../wp-config.php', '/etc/passwd', 'wp-config.php', 'WP-CONFIG.PHP', '.env.local', 'k/site.pem', 'x/.git/config', 'wp-content/uploads/fleetpress-backups/a.php', 'wp-content/plugins/fleetpress-connector/x.php', 'a\\b', '-x', '', 'c:/x' ) as $fp_bad ) {
	check( "path refused: $fp_bad", null === FleetPress_Files::check_path( $fp_bad ) );
}
check( 'inside the root', FleetPress_Files::inside_root( '/var/www/html', '/var/www/html/index.php' ) );
check( 'a sibling folder is outside', ! FleetPress_Files::inside_root( '/var/www/html', '/var/www/html-old/index.php' ) );
check( 'the system is outside', ! FleetPress_Files::inside_root( '/var/www/html', '/etc/passwd' ) );
check( 'good PHP parses', true === FleetPress_Files::php_syntax( "<?php\necho 'hi';\n" ) );
check( 'broken PHP is caught', is_string( FleetPress_Files::php_syntax( "<?php\necho 'hi'\n}" ) ) );

echo "\n$fp_checks checks, $fp_failures failed\n";
exit( $fp_failures > 0 ? 1 : 0 );

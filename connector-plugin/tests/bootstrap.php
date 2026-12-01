<?php
/**
 * A tiny stand-in for WordPress, just enough to load the connector's classes in plain
 * PHP. These tests have no dependencies: `php connector-plugin/tests/run.php`.
 *
 * @package FleetPress_Connector
 */

// phpcs:disable -- Test doubles for WordPress functions.
define( 'ABSPATH', __DIR__ . '/' );
define( 'HOUR_IN_SECONDS', 3600 );

$GLOBALS['fp_options']    = array();
$GLOBALS['fp_transients'] = array();
$GLOBALS['fp_users']      = array();
$GLOBALS['fp_is_ssl']     = true;

function get_option( $name, $default = false ) { return array_key_exists( $name, $GLOBALS['fp_options'] ) ? $GLOBALS['fp_options'][ $name ] : $default; }
function update_option( $name, $value, $autoload = null ) { $GLOBALS['fp_options'][ $name ] = $value; return true; }
function add_option( $name, $value, $deprecated = '', $autoload = null ) { if ( ! array_key_exists( $name, $GLOBALS['fp_options'] ) ) { $GLOBALS['fp_options'][ $name ] = $value; } return true; }
function delete_option( $name ) { unset( $GLOBALS['fp_options'][ $name ] ); return true; }
function get_transient( $name ) { return isset( $GLOBALS['fp_transients'][ $name ] ) ? $GLOBALS['fp_transients'][ $name ] : false; }
function set_transient( $name, $value, $ttl = 0 ) { $GLOBALS['fp_transients'][ $name ] = $value; return true; }
function delete_transient( $name ) { unset( $GLOBALS['fp_transients'][ $name ] ); return true; }
function wp_salt( $scheme = 'auth' ) { return 'test-salt-' . $scheme; }
function __( $text, $domain = null ) { return $text; }
function sanitize_text_field( $text ) { return trim( preg_replace( '/[\r\n\t ]+/', ' ', strip_tags( (string) $text ) ) ); }
function sanitize_key( $key ) { return preg_replace( '/[^a-z0-9_\-]/', '', strtolower( (string) $key ) ); }
function wp_strip_all_tags( $text ) { return trim( strip_tags( (string) $text ) ); }
function wp_unslash( $value ) { return $value; }
function is_ssl() { return $GLOBALS['fp_is_ssl']; }
function wp_generate_uuid4() { return '00000000-0000-4000-8000-000000000000'; }
function get_userdata( $id ) { return isset( $GLOBALS['fp_users'][ $id ] ) ? (object) array( 'ID' => $id, 'caps' => $GLOBALS['fp_users'][ $id ] ) : false; }
function user_can( $user, $capability ) { return is_object( $user ) && in_array( $capability, $user->caps, true ); }
function is_wp_error( $thing ) { return $thing instanceof WP_Error; }

class WP_Error {
	private $code; private $message; private $data;
	public function __construct( $code = '', $message = '', $data = '' ) { $this->code = $code; $this->message = $message; $this->data = $data; }
	public function get_error_code() { return $this->code; }
	public function get_error_message() { return $this->message; }
	public function get_error_data() { return $this->data; }
}

/** An in-memory stand-in for the nonces table. */
class FP_Test_WPDB {
	public $prefix = 'wp_';
	public $rows   = array();
	public function prepare( $query, ...$args ) { return array( $query, $args ); }
	public function suppress_errors( $suppress = true ) { return false; }
	public function query( $prepared ) {
		list( $query, $args ) = $prepared;
		if ( 0 === strpos( $query, 'DELETE' ) ) {
			foreach ( $this->rows as $nonce => $expires ) { if ( $expires < $args[0] ) { unset( $this->rows[ $nonce ] ); } }
			return 0;
		}
		if ( isset( $this->rows[ $args[0] ] ) ) { return false; }
		$this->rows[ $args[0] ] = $args[1];
		return 1;
	}
}
$GLOBALS['wpdb'] = new FP_Test_WPDB();

$fp_includes = dirname( __DIR__ ) . '/fleetpress-connector/includes/';
foreach ( array( 'store', 'log', 'auth', 'pairing', 'backups', 'updater', 'files' ) as $fp_class ) {
	require_once $fp_includes . 'class-fleetpress-' . $fp_class . '.php';
}

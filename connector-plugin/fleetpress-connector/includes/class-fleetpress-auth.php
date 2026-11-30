<?php
/**
 * Request signing. Every request from the app (except pairing) carries an Ed25519
 * signature over a canonical description of the request. See docs/PLAN.md §4.1.
 *
 * This class is also used by the rescue helper, which runs before WordPress has loaded
 * its pluggable functions, so nothing here may depend on them.
 *
 * @package FleetPress_Connector
 */

defined( 'ABSPATH' ) || exit;

/**
 * Verifies signed requests.
 */
class FleetPress_Auth {

	const VERSION        = 'FP1';
	const MAX_SKEW       = 300;
	const NONCE_LIFETIME = 600;

	/**
	 * Builds the canonical string that the app signs and the plugin verifies.
	 *
	 * Lines, joined with "\n":
	 *   FP1, METHOD, route path, sorted query string, timestamp, nonce, hex(sha256(body)).
	 *
	 * @param string $method    HTTP method.
	 * @param string $route     REST route, for example `/fleetpress/v1/updates`. Always this
	 *                          form, whichever URL style carried the request.
	 * @param array  $query     Query parameters. `rest_route` must already be removed.
	 * @param string $timestamp Unix seconds, as sent.
	 * @param string $nonce     Nonce, as sent.
	 * @param string $body      Raw request body.
	 * @return string
	 */
	public static function canonical_string( $method, $route, array $query, $timestamp, $nonce, $body ) {
		return implode(
			"\n",
			array(
				self::VERSION,
				strtoupper( $method ),
				$route,
				self::canonical_query( $query ),
				$timestamp,
				$nonce,
				hash( 'sha256', $body ),
			)
		);
	}

	/**
	 * Query parameters sorted by name then value, each side percent-encoded (RFC 3986).
	 *
	 * @param array $query Query parameters. Only scalar values are signed.
	 * @return string
	 */
	public static function canonical_query( array $query ) {
		$pairs = array();
		foreach ( $query as $name => $value ) {
			if ( is_scalar( $value ) ) {
				$pairs[] = array( (string) $name, (string) $value );
			}
		}
		usort(
			$pairs,
			static function ( $a, $b ) {
				return ( $a[0] === $b[0] ) ? strcmp( $a[1], $b[1] ) : strcmp( $a[0], $b[0] );
			}
		);
		$encoded = array();
		foreach ( $pairs as $pair ) {
			$encoded[] = rawurlencode( $pair[0] ) . '=' . rawurlencode( $pair[1] );
		}
		return implode( '&', $encoded );
	}

	/**
	 * Checks a signature.
	 *
	 * @param string $canonical        The canonical string.
	 * @param string $signature_base64 Signature, standard base64.
	 * @param string $public_base64    Public key, standard base64.
	 * @return bool
	 */
	public static function signature_is_valid( $canonical, $signature_base64, $public_base64 ) {
		// phpcs:disable WordPress.PHP.DiscouragedPHPFunctions.obfuscation_base64_decode -- Decoding a signature and a public key.
		$signature = base64_decode( $signature_base64, true );
		$public    = base64_decode( $public_base64, true );
		// phpcs:enable
		if ( false === $signature || false === $public || SODIUM_CRYPTO_SIGN_BYTES !== strlen( $signature ) || SODIUM_CRYPTO_SIGN_PUBLICKEYBYTES !== strlen( $public ) ) {
			return false;
		}
		try {
			return sodium_crypto_sign_verify_detached( $signature, $canonical, $public );
		} catch ( Exception $e ) {
			return false;
		}
	}

	/**
	 * Whether a timestamp is within the allowed clock difference.
	 *
	 * @param string   $timestamp Unix seconds, as sent.
	 * @param int|null $now       Current time, for tests.
	 * @return bool
	 */
	public static function timestamp_is_fresh( $timestamp, $now = null ) {
		if ( ! is_string( $timestamp ) || ! preg_match( '/^[0-9]{1,12}$/', $timestamp ) ) {
			return false;
		}
		$now = ( null === $now ) ? time() : $now;
		return abs( $now - (int) $timestamp ) <= self::MAX_SKEW;
	}

	/**
	 * Records a nonce as used. Returns false if it was used before (a replay).
	 *
	 * @param string $nonce Nonce, as sent.
	 * @return bool
	 */
	public static function claim_nonce( $nonce ) {
		global $wpdb;
		if ( ! is_string( $nonce ) || ! preg_match( '/^[A-Za-z0-9_-]{16,64}$/', $nonce ) ) {
			return false;
		}
		$table = FleetPress_Store::nonces_table();
		$now   = time();
		// phpcs:disable WordPress.DB.DirectDatabaseQuery, WordPress.DB.PreparedSQL.InterpolatedNotPrepared -- Own table; name built from the prefix.
		$wpdb->query( $wpdb->prepare( "DELETE FROM `{$table}` WHERE expires < %d", $now ) );
		$suppress = $wpdb->suppress_errors( true );
		// The primary key makes this atomic: a second insert of the same nonce fails.
		$inserted = $wpdb->query( $wpdb->prepare( "INSERT INTO `{$table}` (nonce, expires) VALUES (%s, %d)", $nonce, $now + self::NONCE_LIFETIME ) );
		$wpdb->suppress_errors( $suppress );
		// phpcs:enable
		return 1 === $inserted;
	}

	/**
	 * Verifies a signed request and returns the paired app's record.
	 *
	 * Every failure looks the same from outside. The reason is returned only for the
	 * activity log.
	 *
	 * @param string $method  HTTP method.
	 * @param string $route   REST route.
	 * @param array  $query   Query parameters without `rest_route`.
	 * @param string $body    Raw body.
	 * @param array  $headers Lower-case header name => value, for the four `x-fp-*` headers.
	 * @return array{ok: bool, reason?: string, key_id?: string, key?: array}
	 */
	public static function verify( $method, $route, array $query, $body, array $headers ) {
		$key_id    = isset( $headers['x-fp-key-id'] ) ? (string) $headers['x-fp-key-id'] : '';
		$timestamp = isset( $headers['x-fp-timestamp'] ) ? (string) $headers['x-fp-timestamp'] : '';
		$nonce     = isset( $headers['x-fp-nonce'] ) ? (string) $headers['x-fp-nonce'] : '';
		$signature = isset( $headers['x-fp-signature'] ) ? (string) $headers['x-fp-signature'] : '';

		$keys = FleetPress_Store::keys();
		if ( '' === $key_id || ! isset( $keys[ $key_id ]['public_key'] ) ) {
			return array(
				'ok'     => false,
				'reason' => 'unknown_key',
			);
		}
		if ( ! self::timestamp_is_fresh( $timestamp ) ) {
			return array(
				'ok'     => false,
				'reason' => 'stale_timestamp',
			);
		}
		$canonical = self::canonical_string( $method, $route, $query, $timestamp, $nonce, $body );
		if ( ! self::signature_is_valid( $canonical, $signature, $keys[ $key_id ]['public_key'] ) ) {
			return array(
				'ok'     => false,
				'reason' => 'bad_signature',
			);
		}
		// Only now is the nonce recorded, so unsigned junk cannot fill the table.
		if ( ! self::claim_nonce( $nonce ) ) {
			return array(
				'ok'     => false,
				'reason' => 'replayed_nonce',
			);
		}
		return array(
			'ok'     => true,
			'key_id' => $key_id,
			'key'    => $keys[ $key_id ],
		);
	}

	/**
	 * Whether a host name means "this computer", where plain http is allowed for development.
	 *
	 * @param string $host Host name, without port.
	 * @return bool
	 */
	public static function is_local_host( $host ) {
		$host = strtolower( (string) $host );
		return in_array( $host, array( 'localhost', '127.0.0.1', '[::1]', '::1' ), true ) || '.localhost' === substr( $host, -10 );
	}

	/**
	 * Whether this request arrived in a way the connector accepts: HTTPS, or plain http to this computer.
	 *
	 * @return bool
	 */
	public static function transport_is_acceptable() {
		if ( is_ssl() ) {
			return true;
		}
		$host = isset( $_SERVER['HTTP_HOST'] ) ? sanitize_text_field( wp_unslash( $_SERVER['HTTP_HOST'] ) ) : '';
		$host = preg_replace( '/:\d+$/', '', $host );
		return self::is_local_host( $host );
	}
}

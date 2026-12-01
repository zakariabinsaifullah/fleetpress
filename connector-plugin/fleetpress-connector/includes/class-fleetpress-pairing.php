<?php
/**
 * Pairing: how a FleetPress app gets permission to talk to this site.
 *
 * An administrator creates a short code on the Tools → FleetPress page. The app sends
 * that code once, together with its public key. From then on the app signs every
 * request with the matching private key, which never leaves the app's computer.
 *
 * @package FleetPress_Connector
 */

defined( 'ABSPATH' ) || exit;

/**
 * Pairing codes and paired apps.
 */
class FleetPress_Pairing {

	/** Letters and digits that are hard to confuse (no I, L, O, 0 or 1). */
	const ALPHABET      = 'ABCDEFGHJKMNPQRSTUVWXYZ23456789';
	const CODE_LENGTH   = 8;
	const CODE_LIFETIME = 600;
	const MAX_ATTEMPTS  = 5;
	const ATTEMPT_WINDOW = 600;
	const MAX_LABEL_LENGTH = 60;

	/** What a paired administrator must be able to do, or the pairing stops working. */
	const REQUIRED_CAPABILITY = 'update_plugins';

	/**
	 * Creates a new code for an administrator. Any earlier unused code stops working.
	 * Only a hash of the code is stored.
	 *
	 * @param int $user_id The administrator who asked for it.
	 * @return string The code, to show once.
	 */
	public static function create_code( $user_id ) {
		$code = '';
		$last = strlen( self::ALPHABET ) - 1;
		for ( $i = 0; $i < self::CODE_LENGTH; $i++ ) {
			$code .= self::ALPHABET[ random_int( 0, $last ) ];
		}
		update_option(
			FleetPress_Store::OPTION_PAIRING,
			array(
				'hash'    => self::hash( $code ),
				'user_id' => (int) $user_id,
				'expires' => time() + self::CODE_LIFETIME,
			),
			false
		);
		return $code;
	}

	/**
	 * The code that is waiting to be used, without the code itself.
	 *
	 * @return array{hash: string, user_id: int, expires: int}|null
	 */
	public static function pending() {
		$pending = get_option( FleetPress_Store::OPTION_PAIRING );
		if ( ! is_array( $pending ) || empty( $pending['hash'] ) || empty( $pending['expires'] ) || $pending['expires'] < time() ) {
			return null;
		}
		return $pending;
	}

	/**
	 * Cancels the waiting code.
	 */
	public static function cancel() {
		delete_option( FleetPress_Store::OPTION_PAIRING );
	}

	/**
	 * Upper-cases a typed code and drops spaces and dashes, so "abcd-2345" works.
	 *
	 * @param string $code Code as typed.
	 * @return string
	 */
	public static function normalize( $code ) {
		return strtoupper( preg_replace( '/[\s-]+/', '', (string) $code ) );
	}

	/**
	 * A keyed hash of a code. The key is this site's secret salt.
	 *
	 * @param string $code Code.
	 * @return string
	 */
	public static function hash( $code ) {
		return hash_hmac( 'sha256', self::normalize( $code ), wp_salt( 'auth' ) );
	}

	/**
	 * Counts a pairing attempt from an address and says whether it may go ahead.
	 * At most 5 attempts per 10 minutes per address, right or wrong.
	 *
	 * @param string $ip The caller's address.
	 * @return bool
	 */
	public static function attempt_allowed( $ip ) {
		$key      = 'fleetpress_pair_' . md5( (string) $ip );
		$attempts = (int) get_transient( $key );
		if ( $attempts >= self::MAX_ATTEMPTS ) {
			return false;
		}
		set_transient( $key, $attempts + 1, self::ATTEMPT_WINDOW );
		return true;
	}

	/**
	 * Pairs an app.
	 *
	 * @param string $code       The code the user typed into the app.
	 * @param string $public_key The app's Ed25519 public key, standard base64.
	 * @param string $label      A name for the app, shown on the admin page.
	 * @param string $ip         The caller's address.
	 * @return array|WP_Error Details for the app, or an error.
	 */
	public static function pair( $code, $public_key, $label, $ip ) {
		if ( ! FleetPress_Auth::transport_is_acceptable() ) {
			return new WP_Error( 'fleetpress_https_required', __( 'FleetPress only connects over HTTPS.', 'fleetpress-connector' ), array( 'status' => 400 ) );
		}
		if ( ! self::attempt_allowed( $ip ) ) {
			return new WP_Error( 'fleetpress_rate_limited', __( 'Too many pairing attempts. Wait ten minutes and try again.', 'fleetpress-connector' ), array( 'status' => 429 ) );
		}

		// One answer for every kind of wrong: unknown, expired or already used.
		$failed  = new WP_Error( 'fleetpress_pairing_failed', __( 'That pairing code is not valid. Create a new code and try again.', 'fleetpress-connector' ), array( 'status' => 403 ) );
		$pending = self::pending();
		if ( null === $pending || ! is_string( $code ) || ! hash_equals( $pending['hash'], self::hash( $code ) ) ) {
			return $failed;
		}

		// phpcs:ignore WordPress.PHP.DiscouragedPHPFunctions.obfuscation_base64_decode -- Decoding a public key.
		$raw_key = is_string( $public_key ) ? base64_decode( $public_key, true ) : false;
		if ( false === $raw_key || SODIUM_CRYPTO_SIGN_PUBLICKEYBYTES !== strlen( $raw_key ) ) {
			return new WP_Error( 'fleetpress_invalid_key', __( 'The app sent a key this site cannot use.', 'fleetpress-connector' ), array( 'status' => 400 ) );
		}
		$user = get_userdata( $pending['user_id'] );
		if ( ! $user || ! user_can( $user, self::REQUIRED_CAPABILITY ) ) {
			return $failed;
		}

		// The code is single-use: it is gone before anything else happens.
		self::cancel();

		$key_id          = bin2hex( random_bytes( 8 ) );
		$keys            = FleetPress_Store::keys();
		$label           = sanitize_text_field( (string) $label );
		$label           = ( '' === $label ) ? __( 'FleetPress app', 'fleetpress-connector' ) : mb_substr( $label, 0, self::MAX_LABEL_LENGTH );
		$keys[ $key_id ] = array(
			// phpcs:ignore WordPress.PHP.DiscouragedPHPFunctions.obfuscation_base64_encode -- Storing a public key.
			'public_key' => base64_encode( $raw_key ),
			'label'      => $label,
			'user_id'    => (int) $pending['user_id'],
			'created'    => time(),
			'last_used'  => 0,
		);
		FleetPress_Store::save_keys( $keys );
		/* translators: %s: the name of the paired app. */
		FleetPress_Log::add( 'pair', sprintf( __( 'Connected: %s', 'fleetpress-connector' ), $label ) );

		return array(
			'site_id' => FleetPress_Store::site_id(),
			'key_id'  => $key_id,
		);
	}

	/**
	 * Disconnects a paired app.
	 *
	 * @param string $key_id Key ID.
	 * @return bool Whether there was such an app.
	 */
	public static function revoke( $key_id ) {
		$keys = FleetPress_Store::keys();
		if ( ! isset( $keys[ $key_id ] ) ) {
			return false;
		}
		$label = isset( $keys[ $key_id ]['label'] ) ? $keys[ $key_id ]['label'] : '';
		unset( $keys[ $key_id ] );
		FleetPress_Store::save_keys( $keys );
		/* translators: %s: the name of the disconnected app. */
		FleetPress_Log::add( 'unpair', sprintf( __( 'Disconnected: %s', 'fleetpress-connector' ), $label ) );
		return true;
	}

	/**
	 * Notes that a paired app was just used, at most once every five minutes.
	 *
	 * @param string $key_id Key ID.
	 */
	public static function touch( $key_id ) {
		$keys = FleetPress_Store::keys();
		if ( isset( $keys[ $key_id ] ) && ( time() - (int) $keys[ $key_id ]['last_used'] ) > 300 ) {
			$keys[ $key_id ]['last_used'] = time();
			FleetPress_Store::save_keys( $keys );
		}
	}

	/**
	 * Encrypts a pairing code so it can wait in the database until the admin page shows it.
	 *
	 * The key comes from wp-config.php's salts, which are not in the database, so someone
	 * who can only read the database cannot use a waiting code.
	 *
	 * @param string $code   The pairing code.
	 * @param string $secret A secret that is not stored in the database (wp_salt()).
	 * @return string
	 */
	public static function seal_code( $code, $secret ) {
		$key   = sodium_crypto_generichash( 'fleetpress-pairing-code|' . $secret, '', SODIUM_CRYPTO_SECRETBOX_KEYBYTES );
		$nonce = random_bytes( SODIUM_CRYPTO_SECRETBOX_NONCEBYTES );
		return base64_encode( $nonce . sodium_crypto_secretbox( (string) $code, $nonce, $key ) ); // phpcs:ignore WordPress.PHP.DiscouragedPHPFunctions.obfuscation_base64_encode -- binary ciphertext, not obfuscation.
	}

	/**
	 * Decrypts a code sealed by seal_code(). Returns null for anything else.
	 *
	 * @param mixed  $sealed What seal_code() returned.
	 * @param string $secret The same secret.
	 * @return string|null
	 */
	public static function open_code( $sealed, $secret ) {
		$raw = is_string( $sealed ) ? base64_decode( $sealed, true ) : false; // phpcs:ignore WordPress.PHP.DiscouragedPHPFunctions.obfuscation_base64_decode -- see seal_code().
		if ( false === $raw || strlen( $raw ) <= SODIUM_CRYPTO_SECRETBOX_NONCEBYTES ) {
			return null;
		}
		$key   = sodium_crypto_generichash( 'fleetpress-pairing-code|' . $secret, '', SODIUM_CRYPTO_SECRETBOX_KEYBYTES );
		$plain = sodium_crypto_secretbox_open( substr( $raw, SODIUM_CRYPTO_SECRETBOX_NONCEBYTES ), substr( $raw, 0, SODIUM_CRYPTO_SECRETBOX_NONCEBYTES ), $key );
		return false === $plain ? null : $plain;
	}
}

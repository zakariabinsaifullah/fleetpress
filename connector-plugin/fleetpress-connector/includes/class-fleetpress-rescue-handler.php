<?php
/**
 * Handles a rescue request. Loaded by the must-use helper, before normal plugins and
 * before WordPress's pluggable functions, so that a broken plugin cannot stop it.
 *
 * A rescue request is a POST to `/?fleetpress_rescue=1`, signed exactly like a REST
 * request with the route `/fleetpress/v1/rescue`. It can do three things and then exits:
 * switch a plugin off, put a backup back, or answer a ping.
 *
 * @package FleetPress_Connector
 */

defined( 'ABSPATH' ) || exit;

/**
 * Rescue request handler.
 */
class FleetPress_Rescue_Handler {

	const ROUTE = '/fleetpress/v1/rescue';

	/**
	 * Sends a JSON answer and stops.
	 *
	 * @param int   $status HTTP status.
	 * @param array $body   Answer.
	 */
	private static function respond( $status, array $body ) {
		if ( ! headers_sent() ) {
			status_header( $status );
			header( 'Content-Type: application/json; charset=utf-8' );
			nocache_headers();
		}
		echo wp_json_encode( $body );
		exit;
	}

	/**
	 * Handles the request. Never returns.
	 */
	public static function handle() {
		foreach ( array( 'store', 'log', 'auth', 'backups', 'files' ) as $class ) {
			require_once FLEETPRESS_RESCUE_CONNECTOR_DIR . 'includes/class-fleetpress-' . $class . '.php';
		}
		$unauthorized = array(
			'code'    => 'fleetpress_unauthorized',
			'message' => 'Unauthorized.',
		);
		$method = isset( $_SERVER['REQUEST_METHOD'] ) ? strtoupper( sanitize_text_field( wp_unslash( $_SERVER['REQUEST_METHOD'] ) ) ) : '';
		if ( 'POST' !== $method || ! FleetPress_Auth::transport_is_acceptable() ) {
			self::respond( 401, $unauthorized );
		}

		$headers = array();
		foreach ( array( 'key-id', 'timestamp', 'nonce', 'signature' ) as $name ) {
			$server_key                = 'HTTP_X_FP_' . strtoupper( str_replace( '-', '_', $name ) );
			$headers[ 'x-fp-' . $name ] = isset( $_SERVER[ $server_key ] ) ? sanitize_text_field( wp_unslash( $_SERVER[ $server_key ] ) ) : '';
		}
		// phpcs:ignore WordPress.WP.AlternativeFunctions.file_get_contents_file_get_contents -- Reading the raw request body.
		$body   = (string) file_get_contents( 'php://input' );
		$verify = FleetPress_Auth::verify( 'POST', self::ROUTE, array(), $body, $headers );
		if ( ! $verify['ok'] ) {
			self::respond( 401, $unauthorized );
		}

		// The administrator who paired the app must still exist and still be allowed to manage plugins.
		require_once ABSPATH . WPINC . '/pluggable.php';
		$user = get_userdata( (int) $verify['key']['user_id'] );
		if ( ! $user || ! user_can( $user, 'activate_plugins' ) ) {
			self::respond( 401, $unauthorized );
		}

		$request = json_decode( $body, true );
		$action  = is_array( $request ) && isset( $request['action'] ) ? $request['action'] : '';
		switch ( $action ) {
			case 'ping':
				self::respond( 200, array( 'ok' => true ) );
				break;

			case 'disable_plugin':
				$slug = isset( $request['slug'] ) ? $request['slug'] : '';
				if ( ! FleetPress_Backups::is_slug( $slug ) ) {
					self::respond(
						400,
						array(
							'code'    => 'fleetpress_invalid_slug',
							'message' => 'That is not a valid plugin name.',
						)
					);
				}
				$active  = (array) get_option( 'active_plugins', array() );
				$kept    = array();
				$removed = 0;
				foreach ( $active as $file ) {
					$file_slug = ( false === strpos( $file, '/' ) ) ? basename( $file, '.php' ) : dirname( $file );
					if ( $file_slug === $slug ) {
						++$removed;
					} else {
						$kept[] = $file;
					}
				}
				if ( $removed > 0 ) {
					update_option( 'active_plugins', $kept );
				}
				self::respond(
					200,
					array(
						'ok'       => true,
						'disabled' => $removed > 0,
					)
				);
				break;

			case 'write_file':
				// Puts a file back while the site shows a fatal error (an AI change broke it).
				// The same rules as /files/write: file access on, same paths, hash guard.
				$written = FleetPress_Files::write(
					isset( $request['path'] ) ? (string) $request['path'] : '',
					isset( $request['content'] ) ? $request['content'] : null,
					isset( $request['expected_sha256'] ) ? (string) $request['expected_sha256'] : ''
				);
				if ( is_wp_error( $written ) ) {
					$data = $written->get_error_data();
					self::respond(
						isset( $data['status'] ) ? (int) $data['status'] : 500,
						array(
							'code'    => $written->get_error_code(),
							'message' => $written->get_error_message(),
						)
					);
				}
				self::respond( 200, array( 'ok' => true ) );
				break;

			case 'restore':
				$restored = FleetPress_Backups::restore( isset( $request['backup_id'] ) ? $request['backup_id'] : '' );
				if ( is_wp_error( $restored ) ) {
					$data = $restored->get_error_data();
					self::respond(
						isset( $data['status'] ) ? (int) $data['status'] : 500,
						array(
							'code'    => $restored->get_error_code(),
							'message' => $restored->get_error_message(),
						)
					);
				}
				self::respond( 200, array( 'ok' => true ) );
				break;
		}
		self::respond(
			400,
			array(
				'code'    => 'fleetpress_invalid_action',
				'message' => 'Unknown rescue action.',
			)
		);
	}
}

<?php
/**
 * Operation tracking.
 *
 * Shared hosts and proxies often cut a request after 30 to 100 seconds, while an update
 * can take longer. Every changing request carries an operation ID. The outcome is stored
 * under that ID, so after a dropped connection the app can ask what happened instead of
 * guessing or running the update twice. Sending the same ID again never repeats the work.
 *
 * @package FleetPress_Connector
 */

defined( 'ABSPATH' ) || exit;

/**
 * Runs work once per operation ID and remembers the result.
 */
class FleetPress_Operations {

	const STATE_RUNNING = 'running';
	const STATE_DONE    = 'done';
	const STATE_FAILED  = 'failed';

	/** After this long a "running" operation is taken to have died. */
	const STALE_AFTER = 900;
	/** Finished operations are kept this long. */
	const KEEP_FOR = 604800;

	/**
	 * Whether a string is an acceptable operation ID.
	 *
	 * @param mixed $id Candidate ID.
	 * @return bool
	 */
	public static function is_valid_id( $id ) {
		return is_string( $id ) && 1 === preg_match( '/^[A-Za-z0-9-]{8,64}$/', $id );
	}

	/**
	 * Reads an operation.
	 *
	 * @param string $id Operation ID.
	 * @return array{id: string, kind: string, state: string, result: mixed, started: int, finished: int|null}|null
	 */
	public static function get( $id ) {
		global $wpdb;
		$table = FleetPress_Store::operations_table();
		// phpcs:ignore WordPress.DB.DirectDatabaseQuery, WordPress.DB.PreparedSQL.InterpolatedNotPrepared -- Own table; name built from the prefix.
		$row = $wpdb->get_row( $wpdb->prepare( "SELECT * FROM `{$table}` WHERE id = %s", $id ), ARRAY_A );
		if ( ! $row ) {
			return null;
		}
		$state = $row['state'];
		if ( self::STATE_RUNNING === $state && ( time() - (int) $row['started'] ) > self::STALE_AFTER ) {
			$state = self::STATE_FAILED;
		}
		return array(
			'id'       => $row['id'],
			'kind'     => $row['kind'],
			'state'    => $state,
			'result'   => ( null === $row['result'] ) ? null : json_decode( $row['result'], true ),
			'started'  => (int) $row['started'],
			'finished' => ( null === $row['finished'] ) ? null : (int) $row['finished'],
		);
	}

	/**
	 * Turns a result into something that can be stored and sent: errors become arrays.
	 *
	 * @param mixed $result Result of the work.
	 * @return array
	 */
	private static function storable( $result ) {
		if ( is_wp_error( $result ) ) {
			$data = $result->get_error_data();
			return array(
				'error'   => $result->get_error_code(),
				'message' => $result->get_error_message(),
				'status'  => isset( $data['status'] ) ? (int) $data['status'] : 500,
				'detail'  => isset( $data['detail'] ) ? (string) $data['detail'] : '',
			);
		}
		return is_array( $result ) ? $result : array( 'value' => $result );
	}

	/**
	 * Turns a stored result back into what the REST API should return.
	 *
	 * @param array $stored Stored result.
	 * @return array|WP_Error
	 */
	public static function to_response( array $stored ) {
		if ( isset( $stored['error'] ) ) {
			return new WP_Error(
				$stored['error'],
				$stored['message'],
				array(
					'status' => $stored['status'],
					'detail' => isset( $stored['detail'] ) ? $stored['detail'] : '',
				)
			);
		}
		return $stored;
	}

	/**
	 * Saves the end of an operation.
	 *
	 * @param string $id     Operation ID.
	 * @param string $state  Final state.
	 * @param array  $result Storable result.
	 */
	private static function finish( $id, $state, array $result ) {
		global $wpdb;
		// phpcs:ignore WordPress.DB.DirectDatabaseQuery -- Own table.
		$wpdb->update(
			FleetPress_Store::operations_table(),
			array(
				'state'    => $state,
				'result'   => wp_json_encode( $result ),
				'finished' => time(),
			),
			array( 'id' => $id )
		);
	}

	/**
	 * Runs `$work` once for this operation ID.
	 *
	 * - A new ID: the work runs and its result is stored and returned.
	 * - An ID that already finished: the stored result is returned; nothing runs again.
	 * - An ID that is still running, or another operation is: a "busy" error.
	 *
	 * @param mixed    $id   Operation ID from the app.
	 * @param string   $kind What kind of work this is, for example `update_plugin`.
	 * @param callable $work Does the work. Returns an array or a WP_Error.
	 * @return array|WP_Error
	 */
	public static function run( $id, $kind, callable $work ) {
		global $wpdb;
		if ( ! self::is_valid_id( $id ) ) {
			return new WP_Error( 'fleetpress_invalid_operation', __( 'The request needs an operation ID.', 'fleetpress-connector' ), array( 'status' => 400 ) );
		}
		$table = FleetPress_Store::operations_table();
		$now   = time();
		$busy  = new WP_Error( 'fleetpress_busy', __( 'FleetPress is already working on this site. Try again in a moment.', 'fleetpress-connector' ), array( 'status' => 409 ) );

		$existing = self::get( $id );
		if ( null !== $existing ) {
			if ( self::STATE_RUNNING === $existing['state'] ) {
				return $busy;
			}
			return self::to_response( is_array( $existing['result'] ) ? $existing['result'] : self::storable( new WP_Error( 'fleetpress_interrupted', __( 'The work was interrupted before it finished.', 'fleetpress-connector' ) ) ) );
		}

		// phpcs:disable WordPress.DB.DirectDatabaseQuery, WordPress.DB.PreparedSQL.InterpolatedNotPrepared -- Own table; name built from the prefix.
		$wpdb->query( $wpdb->prepare( "DELETE FROM `{$table}` WHERE started < %d", $now - self::KEEP_FOR ) );
		// One changing operation at a time on a site. The check and the insert happen under
		// a short database lock, so two requests arriving together cannot both start.
		$lock = 'fleetpress_op_' . substr( md5( $table ), 0, 16 );
		if ( 1 !== (int) $wpdb->get_var( $wpdb->prepare( 'SELECT GET_LOCK(%s, 5)', $lock ) ) ) {
			return $busy;
		}
		$running = (int) $wpdb->get_var( $wpdb->prepare( "SELECT COUNT(*) FROM `{$table}` WHERE state = %s AND started > %d", self::STATE_RUNNING, $now - self::STALE_AFTER ) );
		$inserted = false;
		if ( 0 === $running ) {
			$suppress = $wpdb->suppress_errors( true );
			$inserted = $wpdb->insert(
				$table,
				array(
					'id'      => $id,
					'kind'    => sanitize_key( $kind ),
					'state'   => self::STATE_RUNNING,
					'started' => $now,
				)
			);
			$wpdb->suppress_errors( $suppress );
		}
		$wpdb->query( $wpdb->prepare( 'SELECT RELEASE_LOCK(%s)', $lock ) );
		// phpcs:enable
		if ( ! $inserted ) {
			return $busy;
		}

		// If PHP dies during the work (fatal error, time limit), say so instead of staying "running".
		$finished = false;
		register_shutdown_function(
			static function () use ( $id, &$finished ) {
				if ( ! $finished ) {
					$last   = error_get_last();
					$detail = $last ? $last['message'] : '';
					self::finish( $id, self::STATE_FAILED, self::storable( new WP_Error( 'fleetpress_interrupted', __( 'The work was interrupted before it finished.', 'fleetpress-connector' ), array( 'detail' => $detail ) ) ) );
				}
			}
		);

		try {
			$result = call_user_func( $work );
		} catch ( Throwable $e ) {
			$result = new WP_Error( 'fleetpress_failed', __( 'Something went wrong on the site.', 'fleetpress-connector' ), array( 'detail' => $e->getMessage() ) );
		}

		$stored   = self::storable( $result );
		$finished = true;
		self::finish( $id, isset( $stored['error'] ) ? self::STATE_FAILED : self::STATE_DONE, $stored );
		return self::to_response( $stored );
	}
}

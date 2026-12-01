<?php
/**
 * The REST API the FleetPress app talks to: `/wp-json/fleetpress/v1/…`
 * (or `/?rest_route=/fleetpress/v1/…` when pretty permalinks are off).
 *
 * @package FleetPress_Connector
 */

defined( 'ABSPATH' ) || exit;

/**
 * REST routes.
 */
class FleetPress_Routes {

	const REST_NAMESPACE = 'fleetpress/v1';

	/**
	 * Hooks.
	 */
	public static function init() {
		add_action( 'rest_api_init', array( __CLASS__, 'register' ) );
	}

	/**
	 * Registers one signed route.
	 *
	 * @param string   $method     GET or POST.
	 * @param string   $route      Route, starting with a slash.
	 * @param string   $capability What the paired administrator must be allowed to do.
	 * @param callable $callback   Handler.
	 */
	private static function signed( $method, $route, $capability, callable $callback ) {
		register_rest_route(
			self::REST_NAMESPACE,
			$route,
			array(
				'methods'             => $method,
				'callback'            => $callback,
				'permission_callback' => static function ( WP_REST_Request $request ) use ( $capability ) {
					return FleetPress_Routes::authorize( $request, $capability );
				},
			)
		);
	}

	/**
	 * Registers the routes.
	 */
	public static function register() {
		register_rest_route(
			self::REST_NAMESPACE,
			'/pair',
			array(
				'methods'             => 'POST',
				'callback'            => array( __CLASS__, 'pair' ),
				// Not signed: protected by the single-use pairing code and the attempt limit.
				'permission_callback' => '__return_true',
			)
		);

		self::signed( 'POST', '/unpair', 'read', array( __CLASS__, 'unpair' ) );
		self::signed( 'GET', '/info', 'update_plugins', array( __CLASS__, 'info' ) );
		self::signed( 'GET', '/updates', 'update_plugins', array( __CLASS__, 'updates' ) );
		self::signed( 'GET', '/health/self', 'update_plugins', array( __CLASS__, 'health' ) );
		self::signed( 'GET', '/operation/(?P<id>[A-Za-z0-9-]{8,64})', 'update_plugins', array( __CLASS__, 'operation' ) );

		self::signed( 'POST', '/backup', 'update_plugins', array( __CLASS__, 'backup' ) );
		self::signed( 'GET', '/backups', 'update_plugins', array( __CLASS__, 'backups' ) );
		self::signed( 'POST', '/backup/delete', 'update_plugins', array( __CLASS__, 'backup_delete' ) );
		self::signed( 'GET', '/backup/download', 'update_plugins', array( __CLASS__, 'backup_download' ) );
		self::signed( 'POST', '/backup/upload', 'update_plugins', array( __CLASS__, 'backup_upload' ) );
		self::signed( 'POST', '/restore', 'update_plugins', array( __CLASS__, 'restore' ) );

		self::signed( 'POST', '/update/core', 'update_core', array( __CLASS__, 'update_core' ) );
		self::signed( 'POST', '/update/core/database', 'update_core', array( __CLASS__, 'update_core_database' ) );
		self::signed( 'POST', '/update/plugin', 'update_plugins', array( __CLASS__, 'update_plugin' ) );
		self::signed( 'POST', '/update/theme', 'update_themes', array( __CLASS__, 'update_theme' ) );
		self::signed( 'POST', '/update/translations', 'update_plugins', array( __CLASS__, 'update_translations' ) );
		self::signed( 'POST', '/cache/flush', 'update_plugins', array( __CLASS__, 'cache_flush' ) );
		self::signed( 'POST', '/plugin/install', 'install_plugins', array( __CLASS__, 'plugin_install' ) );
		self::signed( 'POST', '/maintenance/clear', 'update_plugins', array( __CLASS__, 'maintenance_clear' ) );
		// AI features (off unless an administrator switches file access on).
		self::signed( 'GET', '/files/read', 'update_plugins', array( __CLASS__, 'files_read' ) );
		self::signed( 'POST', '/files/write', 'update_plugins', array( __CLASS__, 'files_write' ) );
		self::signed( 'GET', '/seo/meta', 'edit_posts', array( __CLASS__, 'seo_meta' ) );
		self::signed( 'POST', '/seo/meta', 'edit_posts', array( __CLASS__, 'seo_meta_write' ) );
	}

	/**
	 * Decides whether a signed request may go ahead. Every refusal looks the same.
	 *
	 * @param WP_REST_Request $request    Request.
	 * @param string          $capability Needed capability.
	 * @return true|WP_Error
	 */
	public static function authorize( WP_REST_Request $request, $capability ) {
		$unauthorized = new WP_Error( 'fleetpress_unauthorized', __( 'Unauthorized.', 'fleetpress-connector' ), array( 'status' => 401 ) );
		if ( ! FleetPress_Auth::transport_is_acceptable() ) {
			return $unauthorized;
		}
		$query = $request->get_query_params();
		// The same request can arrive as /wp-json/… or as ?rest_route=…; the signature covers neither form's routing.
		unset( $query['rest_route'] );
		$headers = array(
			'x-fp-key-id'    => (string) $request->get_header( 'x_fp_key_id' ),
			'x-fp-timestamp' => (string) $request->get_header( 'x_fp_timestamp' ),
			'x-fp-nonce'     => (string) $request->get_header( 'x_fp_nonce' ),
			'x-fp-signature' => (string) $request->get_header( 'x_fp_signature' ),
		);
		$verify = FleetPress_Auth::verify( $request->get_method(), $request->get_route(), $query, (string) $request->get_body(), $headers );
		if ( ! $verify['ok'] ) {
			return $unauthorized;
		}

		// The administrator who paired the app must still exist and still be allowed to do this.
		$user = get_userdata( (int) $verify['key']['user_id'] );
		if ( ! $user || ! user_can( $user, FleetPress_Pairing::REQUIRED_CAPABILITY ) || ! user_can( $user, $capability ) ) {
			return $unauthorized;
		}
		wp_set_current_user( $user->ID );
		FleetPress_Pairing::touch( $verify['key_id'] );
		$request->set_param( 'fleetpress_key_id', $verify['key_id'] );
		return true;
	}

	/**
	 * GET /backup/download?backup_id= : a backup file's bytes, base64 in JSON (up to 50 MB),
	 * so the app can keep a copy off the site.
	 *
	 * @param WP_REST_Request $request Request.
	 * @return array|WP_Error
	 */
	public static function backup_download( WP_REST_Request $request ) {
		$path = FleetPress_Backups::path( (string) $request->get_param( 'backup_id' ) );
		if ( is_wp_error( $path ) ) {
			return $path;
		}
		if ( filesize( $path ) > 50 * 1024 * 1024 ) {
			return new WP_Error( 'fleetpress_file_too_large', __( 'This backup is too large to download through the plugin.', 'fleetpress-connector' ), array( 'status' => 413 ) );
		}
		// phpcs:ignore WordPress.WP.AlternativeFunctions.file_get_contents_file_get_contents -- A local backup file.
		$bytes = (string) file_get_contents( $path );
		return array(
			'backup_id' => basename( $path ),
			'size'      => strlen( $bytes ),
			// phpcs:ignore WordPress.PHP.DiscouragedPHPFunctions.obfuscation_base64_encode -- Binary file in JSON.
			'content'   => base64_encode( $bytes ),
		);
	}

	/**
	 * POST /backup/upload?backup_id= with the raw file: puts a backup kept by the app back
	 * on the site under its own name, so it can be restored. Never overwrites a backup.
	 *
	 * @param WP_REST_Request $request Request.
	 * @return array|WP_Error
	 */
	public static function backup_upload( WP_REST_Request $request ) {
		$name = (string) $request->get_param( 'backup_id' );
		$dir  = FleetPress_Backups::dir();
		if ( is_wp_error( $dir ) ) {
			return $dir;
		}
		if ( null === FleetPress_Backups::parse_name( $name ) ) {
			return new WP_Error( 'fleetpress_invalid_backup', __( 'That is not a FleetPress backup.', 'fleetpress-connector' ), array( 'status' => 400 ) );
		}
		if ( file_exists( $dir . $name ) ) {
			return array( 'backup' => FleetPress_Backups::describe( $name ) );
		}
		$bytes = (string) $request->get_body();
		// phpcs:ignore WordPress.WP.AlternativeFunctions.file_system_operations_file_put_contents -- Into the protected backups folder.
		if ( '' === $bytes || false === file_put_contents( $dir . '.partial-' . $name, $bytes ) || ! rename( $dir . '.partial-' . $name, $dir . $name ) ) { // phpcs:ignore WordPress.WP.AlternativeFunctions.rename_rename
			return new WP_Error( 'fleetpress_failed', __( 'The site could not save the backup.', 'fleetpress-connector' ), array( 'status' => 500 ) );
		}
		FleetPress_Log::add( 'backup', __( 'A backup was put back on the site from the app', 'fleetpress-connector' ) );
		return array( 'backup' => FleetPress_Backups::describe( $name ) );
	}

	/**
	 * GET /files/read?path=
	 *
	 * @param WP_REST_Request $request Request.
	 * @return array|WP_Error
	 */
	public static function files_read( WP_REST_Request $request ) {
		return FleetPress_Files::read( (string) $request->get_param( 'path' ) );
	}

	/**
	 * POST /files/write {path, content, expected_sha256}
	 *
	 * @param WP_REST_Request $request Request.
	 * @return array|WP_Error
	 */
	public static function files_write( WP_REST_Request $request ) {
		$body = self::body( $request );
		return FleetPress_Files::write(
			isset( $body['path'] ) ? (string) $body['path'] : '',
			isset( $body['content'] ) ? $body['content'] : null,
			isset( $body['expected_sha256'] ) ? (string) $body['expected_sha256'] : ''
		);
	}

	/**
	 * GET /seo/meta?post_id=
	 *
	 * @param WP_REST_Request $request Request.
	 * @return array|WP_Error
	 */
	public static function seo_meta( WP_REST_Request $request ) {
		return FleetPress_Files::seo_read( (int) $request->get_param( 'post_id' ) );
	}

	/**
	 * POST /seo/meta {post_id, field, value}
	 *
	 * @param WP_REST_Request $request Request.
	 * @return array|WP_Error
	 */
	public static function seo_meta_write( WP_REST_Request $request ) {
		$body = self::body( $request );
		return FleetPress_Files::seo_write(
			isset( $body['post_id'] ) ? (int) $body['post_id'] : 0,
			isset( $body['field'] ) ? (string) $body['field'] : '',
			isset( $body['value'] ) ? $body['value'] : null
		);
	}

	/**
	 * The JSON body of a request, as an array.
	 *
	 * @param WP_REST_Request $request Request.
	 * @return array
	 */
	private static function body( WP_REST_Request $request ) {
		$body = json_decode( (string) $request->get_body(), true );
		return is_array( $body ) ? $body : array();
	}

	/**
	 * What this site can do for the app.
	 *
	 * @return array
	 */
	private static function capabilities() {
		$rescue = FleetPress_Rescue::status();
		return array(
			'db_backup'     => FleetPress_Database::is_available(),
			'rescue'        => $rescue['available'],
			'core_rollback' => false,
			'file_access'   => FleetPress_Files::enabled(),
			'loopback'      => FleetPress_Updater::loopback_works(),
			'self_update'   => true,
			// This version accepts `no_backup` on plugin and theme updates.
			'update_without_backup' => true,
		);
	}

	/**
	 * POST /pair
	 *
	 * @param WP_REST_Request $request Request.
	 * @return array|WP_Error
	 */
	public static function pair( WP_REST_Request $request ) {
		$body   = self::body( $request );
		$ip     = isset( $_SERVER['REMOTE_ADDR'] ) ? sanitize_text_field( wp_unslash( $_SERVER['REMOTE_ADDR'] ) ) : '';
		$paired = FleetPress_Pairing::pair(
			isset( $body['code'] ) ? $body['code'] : '',
			isset( $body['app_public_key'] ) ? $body['app_public_key'] : '',
			isset( $body['app_label'] ) ? $body['app_label'] : '',
			$ip
		);
		if ( is_wp_error( $paired ) ) {
			return $paired;
		}
		return array_merge(
			$paired,
			array(
				'connector_version' => FLEETPRESS_CONNECTOR_VERSION,
				'wp_version'        => (string) get_bloginfo( 'version' ),
				'capabilities'      => self::capabilities(),
			)
		);
	}

	/**
	 * POST /unpair
	 *
	 * @param WP_REST_Request $request Request.
	 * @return array
	 */
	public static function unpair( WP_REST_Request $request ) {
		return array( 'unpaired' => FleetPress_Pairing::revoke( (string) $request->get_param( 'fleetpress_key_id' ) ) );
	}

	/**
	 * GET /info
	 *
	 * @return array
	 */
	public static function info() {
		FleetPress_Updater::load_admin();
		return array(
			'site_id'           => FleetPress_Store::site_id(),
			'connector_version' => FLEETPRESS_CONNECTOR_VERSION,
			'wp_version'        => (string) get_bloginfo( 'version' ),
			'php_version'       => PHP_VERSION,
			'site_url'          => (string) get_option( 'siteurl' ),
			'multisite'         => is_multisite(),
			'filesystem_method' => (string) get_filesystem_method(),
			'free_disk_kb'      => function_exists( 'disk_free_space' ) ? (int) ( (float) @disk_free_space( WP_CONTENT_DIR ) / 1024 ) : null, // phpcs:ignore WordPress.PHP.NoSilencedErrors.Discouraged -- Some hosts disable it.
			'upload_max_bytes'  => (int) wp_max_upload_size(),
			'capabilities'      => self::capabilities(),
		);
	}

	/**
	 * GET /updates
	 *
	 * @param WP_REST_Request $request Request.
	 * @return array
	 */
	public static function updates( WP_REST_Request $request ) {
		return FleetPress_Updater::inventory( '1' === (string) $request->get_param( 'refresh' ) );
	}

	/**
	 * GET /health/self
	 *
	 * @return array
	 */
	public static function health() {
		return FleetPress_Updater::loopback();
	}

	/**
	 * GET /operation/{id}
	 *
	 * @param WP_REST_Request $request Request.
	 * @return array|WP_Error
	 */
	public static function operation( WP_REST_Request $request ) {
		$operation = FleetPress_Operations::get( (string) $request['id'] );
		if ( null === $operation ) {
			return new WP_Error( 'fleetpress_not_found', __( 'There is no such operation.', 'fleetpress-connector' ), array( 'status' => 404 ) );
		}
		return array(
			'state'  => $operation['state'],
			'kind'   => $operation['kind'],
			'result' => $operation['result'],
		);
	}

	/**
	 * Runs changing work once per operation ID and writes it to the activity log.
	 *
	 * @param WP_REST_Request $request Request.
	 * @param string          $kind    Kind of work.
	 * @param string          $label   What to write in the activity log.
	 * @param callable        $work    The work.
	 * @return array|WP_Error
	 */
	private static function operate( WP_REST_Request $request, $kind, $label, callable $work ) {
		$body   = self::body( $request );
		$id     = isset( $body['operation_id'] ) ? $body['operation_id'] : $request->get_param( 'operation_id' );
		$result = FleetPress_Operations::run( $id, $kind, $work );
		$failed = is_wp_error( $result ) || ( is_array( $result ) && isset( $result['success'] ) && ! $result['success'] );
		if ( ! is_wp_error( $result ) || 'fleetpress_busy' !== $result->get_error_code() ) {
			FleetPress_Log::add( $kind, $label, ! $failed );
		}
		return $result;
	}

	/**
	 * POST /backup {kind, slug, cursor?}
	 *
	 * Folders are backed up in one request. A database backup works in steps: the app
	 * keeps sending the returned cursor until `done` is true.
	 *
	 * @param WP_REST_Request $request Request.
	 * @return array|WP_Error
	 */
	public static function backup( WP_REST_Request $request ) {
		$body = self::body( $request );
		$kind = isset( $body['kind'] ) ? (string) $body['kind'] : '';
		$slug = isset( $body['slug'] ) ? (string) $body['slug'] : '';

		if ( 'db' === $kind ) {
			$step = FleetPress_Database::export_step( isset( $body['cursor'] ) && is_array( $body['cursor'] ) ? $body['cursor'] : null );
			if ( ! is_wp_error( $step ) && $step['done'] ) {
				FleetPress_Log::add( 'backup', __( 'Backed up the database', 'fleetpress-connector' ) );
			}
			return $step;
		}

		$version = null;
		if ( 'plugin' === $kind && FleetPress_Backups::is_slug( $slug ) ) {
			$file    = FleetPress_Updater::plugin_file( $slug );
			$data    = $file ? get_plugin_data( WP_PLUGIN_DIR . '/' . $file, false, false ) : array();
			$version = isset( $data['Version'] ) ? (string) $data['Version'] : null;
		} elseif ( 'theme' === $kind && FleetPress_Backups::is_slug( $slug ) ) {
			$version = (string) wp_get_theme( $slug )->get( 'Version' );
		}
		$backup = FleetPress_Backups::create( $kind, $slug, $version );
		/* translators: %s: what was backed up, for example "plugin akismet". */
		FleetPress_Log::add( 'backup', sprintf( __( 'Backed up %s', 'fleetpress-connector' ), trim( $kind . ' ' . $slug ) ), ! is_wp_error( $backup ) );
		return is_wp_error( $backup ) ? $backup : array(
			'done'   => true,
			'cursor' => null,
			'backup' => $backup,
		);
	}

	/**
	 * GET /backups
	 *
	 * @return array
	 */
	public static function backups() {
		return array( 'backups' => FleetPress_Backups::all() );
	}

	/**
	 * POST /backup/delete {backup_id}
	 *
	 * @param WP_REST_Request $request Request.
	 * @return array|WP_Error
	 */
	public static function backup_delete( WP_REST_Request $request ) {
		$body    = self::body( $request );
		$deleted = FleetPress_Backups::delete( isset( $body['backup_id'] ) ? $body['backup_id'] : '' );
		return is_wp_error( $deleted ) ? $deleted : array( 'deleted' => true );
	}

	/**
	 * POST /restore {backup_id, cursor?}
	 *
	 * @param WP_REST_Request $request Request.
	 * @return array|WP_Error
	 */
	public static function restore( WP_REST_Request $request ) {
		$body      = self::body( $request );
		$backup_id = isset( $body['backup_id'] ) ? $body['backup_id'] : '';
		$parts     = FleetPress_Backups::parse_name( $backup_id );

		if ( null !== $parts && 'db' === $parts['kind'] ) {
			$step = FleetPress_Database::import_step( $backup_id, isset( $body['cursor'] ) && is_array( $body['cursor'] ) ? $body['cursor'] : null );
			if ( is_wp_error( $step ) || $step['done'] ) {
				FleetPress_Log::add( 'restore', __( 'Restored the database', 'fleetpress-connector' ), ! is_wp_error( $step ) );
			}
			return $step;
		}
		$restored = FleetPress_Backups::restore( $backup_id );
		/* translators: %s: what was restored, for example "plugin akismet". */
		FleetPress_Log::add( 'restore', sprintf( __( 'Restored %s', 'fleetpress-connector' ), $parts ? trim( $parts['kind'] . ' ' . $parts['target'] ) : '' ), ! is_wp_error( $restored ) );
		return is_wp_error( $restored ) ? $restored : array(
			'done'   => true,
			'cursor' => null,
		);
	}

	/**
	 * POST /update/core {policy, backup_id, operation_id}
	 *
	 * @param WP_REST_Request $request Request.
	 * @return array|WP_Error
	 */
	public static function update_core( WP_REST_Request $request ) {
		$body = self::body( $request );
		return self::operate(
			$request,
			'update_core',
			__( 'Updated WordPress', 'fleetpress-connector' ),
			static function () use ( $body ) {
				return FleetPress_Updater::update_core( isset( $body['policy'] ) ? $body['policy'] : 'minor', isset( $body['backup_id'] ) ? $body['backup_id'] : '' );
			}
		);
	}

	/**
	 * POST /update/core/database
	 *
	 * @return array
	 */
	public static function update_core_database() {
		return FleetPress_Updater::upgrade_database();
	}

	/**
	 * POST /update/plugin {slug, backup_id | no_backup: true, operation_id}
	 *
	 * `no_backup` must be exactly `true`: the app sends it only when its user switched these
	 * backups off. Without it, an update with no valid backup is refused.
	 *
	 * @param WP_REST_Request $request Request.
	 * @return array|WP_Error
	 */
	public static function update_plugin( WP_REST_Request $request ) {
		$body = self::body( $request );
		$slug = isset( $body['slug'] ) ? (string) $body['slug'] : '';
		return self::operate(
			$request,
			'update_plugin',
			/* translators: %s: plugin slug. */
			sprintf( __( 'Updated plugin %s', 'fleetpress-connector' ), sanitize_key( $slug ) ),
			static function () use ( $body, $slug ) {
				return FleetPress_Updater::update_plugin( $slug, isset( $body['backup_id'] ) ? $body['backup_id'] : '', isset( $body['no_backup'] ) && true === $body['no_backup'] );
			}
		);
	}

	/**
	 * POST /update/theme {slug, backup_id | no_backup: true, operation_id}
	 *
	 * `no_backup` must be exactly `true`: the app sends it only when its user switched these
	 * backups off. Without it, an update with no valid backup is refused.
	 *
	 * @param WP_REST_Request $request Request.
	 * @return array|WP_Error
	 */
	public static function update_theme( WP_REST_Request $request ) {
		$body = self::body( $request );
		$slug = isset( $body['slug'] ) ? (string) $body['slug'] : '';
		return self::operate(
			$request,
			'update_theme',
			/* translators: %s: theme slug. */
			sprintf( __( 'Updated theme %s', 'fleetpress-connector' ), sanitize_key( $slug ) ),
			static function () use ( $body, $slug ) {
				return FleetPress_Updater::update_theme( $slug, isset( $body['backup_id'] ) ? $body['backup_id'] : '', isset( $body['no_backup'] ) && true === $body['no_backup'] );
			}
		);
	}

	/**
	 * POST /update/translations {operation_id}
	 *
	 * @param WP_REST_Request $request Request.
	 * @return array|WP_Error
	 */
	public static function update_translations( WP_REST_Request $request ) {
		return self::operate( $request, 'update_translations', __( 'Updated translations', 'fleetpress-connector' ), array( 'FleetPress_Updater', 'update_translations' ) );
	}

	/**
	 * POST /cache/flush
	 *
	 * @return array
	 */
	public static function cache_flush() {
		$flushed = FleetPress_Cache::flush();
		FleetPress_Log::add( 'cache_flush', __( 'Cleared caches', 'fleetpress-connector' ) );
		return $flushed;
	}

	/**
	 * POST /plugin/install?activate=0|1&operation_id=… with the zip as the raw body.
	 *
	 * Not multipart: PHP cannot read the raw bytes of a multipart request, so they could
	 * not be covered by the signature.
	 *
	 * @param WP_REST_Request $request Request.
	 * @return array|WP_Error
	 */
	public static function plugin_install( WP_REST_Request $request ) {
		$bytes    = (string) $request->get_body();
		$activate = '1' === (string) $request->get_param( 'activate' );
		return self::operate(
			$request,
			'plugin_install',
			__( 'Installed a plugin from a zip file', 'fleetpress-connector' ),
			static function () use ( $bytes, $activate ) {
				return FleetPress_Updater::install_zip( $bytes, $activate );
			}
		);
	}

	/**
	 * POST /maintenance/clear
	 *
	 * WordPress shows its "briefly unavailable" page for up to ten minutes while a
	 * `.maintenance` file exists, and during that time no request reaches this plugin.
	 * This removes a leftover file once WordPress has stopped honouring it.
	 *
	 * @return array
	 */
	public static function maintenance_clear() {
		$file    = ABSPATH . '.maintenance';
		$existed = is_file( $file );
		if ( $existed ) {
			// phpcs:ignore WordPress.PHP.NoSilencedErrors.Discouraged, WordPress.WP.AlternativeFunctions.unlink_unlink -- A WordPress core file left behind by an update.
			@unlink( $file );
		}
		return array( 'cleared' => $existed && ! is_file( $file ) );
	}
}

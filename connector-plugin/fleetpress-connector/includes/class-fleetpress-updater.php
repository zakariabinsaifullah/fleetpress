<?php
/**
 * Reading what is installed, and installing updates with WordPress's own upgraders.
 *
 * @package FleetPress_Connector
 */

defined( 'ABSPATH' ) || exit;

/**
 * Inventory and updates.
 */
class FleetPress_Updater {

	/** Text WordPress shows when a page is broken. */
	const FATAL_MARKERS = array( 'There has been a critical error', 'Fatal error', 'Error establishing a database connection' );

	/**
	 * Loads the wp-admin code the upgraders need.
	 */
	public static function load_admin() {
		require_once ABSPATH . 'wp-admin/includes/file.php';
		require_once ABSPATH . 'wp-admin/includes/misc.php';
		require_once ABSPATH . 'wp-admin/includes/plugin.php';
		require_once ABSPATH . 'wp-admin/includes/theme.php';
		require_once ABSPATH . 'wp-admin/includes/update.php';
		require_once ABSPATH . 'wp-admin/includes/class-wp-upgrader.php';
		require_once FLEETPRESS_CONNECTOR_DIR . 'includes/class-fleetpress-upgrader-skin.php';
	}

	/**
	 * Gives a long update room to finish even if the app's connection drops.
	 */
	private static function prepare_for_long_work() {
		// phpcs:ignore WordPress.PHP.NoSilencedErrors.Discouraged, Squiz.PHP.DiscouragedFunctions.Discouraged -- Hosts may forbid it; that is fine.
		@set_time_limit( 300 );
		ignore_user_abort( true );
	}

	/**
	 * Whether WordPress can write files itself. If it needs FTP details, FleetPress cannot update.
	 *
	 * @return true|WP_Error
	 */
	public static function filesystem_ready() {
		self::load_admin();
		if ( 'direct' !== get_filesystem_method() || ! WP_Filesystem() ) {
			return new WP_Error(
				'fleetpress_filesystem_credentials_required',
				__( 'WordPress on this site asks for FTP details before it can change files, so FleetPress cannot update it.', 'fleetpress-connector' ),
				array( 'status' => 409 )
			);
		}
		return true;
	}

	/**
	 * Requests this site's own home page, to see whether the site still loads.
	 *
	 * @return array{works: bool, ok: bool, status: int}
	 *               `works` is false when the site cannot reach itself at all (some hosts block that).
	 */
	public static function loopback() {
		$response = wp_remote_get(
			add_query_arg( 'fp', time(), home_url( '/' ) ),
			array(
				'timeout'     => 15,
				'redirection' => 3,
				'sslverify'   => false,
				'cookies'     => array(),
				'headers'     => array( 'Cache-Control' => 'no-cache' ),
			)
		);
		if ( is_wp_error( $response ) ) {
			return array(
				'works'  => false,
				'ok'     => false,
				'status' => 0,
			);
		}
		$status = (int) wp_remote_retrieve_response_code( $response );
		$body   = (string) wp_remote_retrieve_body( $response );
		$broken = $status >= 500;
		foreach ( self::FATAL_MARKERS as $marker ) {
			$broken = $broken || false !== strpos( $body, $marker );
		}
		return array(
			'works'  => true,
			'ok'     => ! $broken,
			'status' => $status,
		);
	}

	/**
	 * Checks the site after its code changed.
	 *
	 * PHP's opcache can keep serving the old code for a few seconds after files change
	 * (`opcache.revalidate_freq`), so a check made at once can pass while the site is
	 * about to break. The cache is told to forget the changed files, and a check that
	 * passes is made a second time after that window.
	 *
	 * @param string $changed_dir A folder whose PHP files changed.
	 * @return array{works: bool, ok: bool, status: int}
	 */
	public static function loopback_after_change( $changed_dir ) {
		if ( function_exists( 'wp_opcache_invalidate_directory' ) && is_dir( $changed_dir . '/plugins' ) ) {
			// Cheap and targeted: WordPress already did this for the folder it replaced.
			clearstatcache();
		}
		$check = self::loopback();
		if ( ! $check['works'] || ! $check['ok'] ) {
			return $check;
		}
		$opcache_on = function_exists( 'opcache_get_status' ) && filter_var( ini_get( 'opcache.enable' ), FILTER_VALIDATE_BOOLEAN );
		if ( $opcache_on ) {
			$window = max( (int) ini_get( 'opcache.revalidate_freq' ), (int) ini_get( 'opcache.file_update_protection' ) );
			sleep( min( 5, max( 1, $window + 1 ) ) );
			$check = self::loopback();
		}
		return $check;
	}

	/**
	 * Whether this site can check itself, remembered for an hour.
	 *
	 * @return bool
	 */
	public static function loopback_works() {
		$known = get_option( FleetPress_Store::OPTION_LOOPBACK );
		if ( is_array( $known ) && isset( $known['at'], $known['works'] ) && ( time() - (int) $known['at'] ) < HOUR_IN_SECONDS ) {
			return (bool) $known['works'];
		}
		$check = self::loopback();
		update_option(
			FleetPress_Store::OPTION_LOOPBACK,
			array(
				'at'    => time(),
				'works' => $check['works'],
			),
			false
		);
		return $check['works'];
	}

	/**
	 * The plugin file (`folder/file.php`) for a slug, or null.
	 *
	 * @param string $slug Plugin slug.
	 * @return string|null
	 */
	public static function plugin_file( $slug ) {
		self::load_admin();
		foreach ( array_keys( get_plugins() ) as $file ) {
			if ( self::plugin_slug( $file ) === $slug ) {
				return $file;
			}
		}
		return null;
	}

	/**
	 * The slug of a plugin file: its folder, or the file name for single-file plugins.
	 *
	 * @param string $file Plugin file, such as `akismet/akismet.php` or `hello.php`.
	 * @return string
	 */
	public static function plugin_slug( $file ) {
		return ( false === strpos( $file, '/' ) ) ? basename( $file, '.php' ) : dirname( $file );
	}

	/**
	 * Why an offered update cannot be installed, or null if it can.
	 *
	 * @param object|array $offer The update WordPress knows about.
	 * @return string|null `requirements` or `licence`.
	 */
	private static function blocked_reason( $offer ) {
		$offer = (array) $offer;
		if ( ! empty( $offer['requires'] ) && ! is_wp_version_compatible( $offer['requires'] ) ) {
			return 'requirements';
		}
		if ( ! empty( $offer['requires_php'] ) && ! is_php_version_compatible( $offer['requires_php'] ) ) {
			return 'requirements';
		}
		// An update with no download is a premium plugin waiting for a licence.
		if ( empty( $offer['package'] ) ) {
			return 'licence';
		}
		return null;
	}

	/**
	 * The update WordPress knows about for a plugin or theme, if it is newer than what is installed.
	 *
	 * Updates that can be installed are under `response`. Updates WordPress holds back,
	 * because they need a newer WordPress or PHP, are under `no_update` with the newer
	 * version number; those are reported too, marked as blocked.
	 *
	 * @param object|false $updates   The `update_plugins` or `update_themes` site transient.
	 * @param string       $key       Plugin file or theme stylesheet.
	 * @param string       $installed Installed version.
	 * @return object|array|null
	 */
	private static function offer_for( $updates, $key, $installed ) {
		if ( isset( $updates->response[ $key ] ) ) {
			return $updates->response[ $key ];
		}
		if ( isset( $updates->no_update[ $key ] ) ) {
			$held    = (array) $updates->no_update[ $key ];
			$version = isset( $held['new_version'] ) ? (string) $held['new_version'] : '';
			if ( '' !== $version && version_compare( $version, $installed, '>' ) ) {
				return $updates->no_update[ $key ];
			}
		}
		return null;
	}

	/**
	 * The WordPress core updates on offer: array( newest version, kind, newest minor version ).
	 *
	 * @return array{version: string|null, kind: string|null, minor: string|null}
	 */
	private static function core_offers() {
		$current = get_bloginfo( 'version' );
		$branch  = implode( '.', array_slice( explode( '.', $current ), 0, 2 ) );
		$major   = null;
		$minor   = null;
		foreach ( (array) get_core_updates() as $update ) {
			if ( ! isset( $update->response, $update->version ) || 'upgrade' !== $update->response || version_compare( $update->version, $current, '<=' ) ) {
				continue;
			}
			$same_branch = ( 0 === strpos( $update->version . '.', $branch . '.' ) );
			if ( $same_branch ) {
				$minor = ( null === $minor || version_compare( $update->version, $minor, '>' ) ) ? $update->version : $minor;
			} else {
				$major = ( null === $major || version_compare( $update->version, $major, '>' ) ) ? $update->version : $major;
			}
		}
		return array(
			'version' => ( null !== $major ) ? $major : $minor,
			'kind'    => ( null !== $major ) ? 'major' : ( ( null !== $minor ) ? 'minor' : null ),
			'minor'   => ( null !== $major ) ? $minor : null,
		);
	}

	/**
	 * Core, plugins, themes and translations, with the updates on offer.
	 * Every value has a fixed type, so the app never has to guess.
	 *
	 * @param bool $refresh Ask wordpress.org (and premium plugins) for fresh update information first.
	 * @return array
	 */
	public static function inventory( $refresh ) {
		self::load_admin();
		if ( $refresh ) {
			wp_clean_update_cache();
			wp_version_check();
			wp_update_plugins();
			wp_update_themes();
		}

		$core           = self::core_offers();
		$plugin_updates = get_site_transient( 'update_plugins' );
		$theme_updates  = get_site_transient( 'update_themes' );
		$auto_plugins   = (array) get_site_option( 'auto_update_plugins', array() );
		$auto_themes    = (array) get_site_option( 'auto_update_themes', array() );

		$plugins = array();
		foreach ( get_plugins() as $file => $data ) {
			$offer     = self::offer_for( $plugin_updates, $file, (string) $data['Version'] );
			$plugins[] = array(
				'slug'                  => self::plugin_slug( $file ),
				'name'                  => (string) $data['Name'],
				'version'               => (string) $data['Version'],
				'update_version'        => $offer && ! empty( $offer->new_version ) ? (string) $offer->new_version : null,
				'active'                => is_plugin_active( $file ),
				'auto_update'           => in_array( $file, $auto_plugins, true ),
				'update_blocked_reason' => $offer ? self::blocked_reason( $offer ) : null,
			);
		}

		$themes = array();
		$active = get_stylesheet();
		$parent = get_template();
		foreach ( wp_get_themes() as $stylesheet => $theme ) {
			$offer    = self::offer_for( $theme_updates, $stylesheet, (string) $theme->get( 'Version' ) );
			$offer    = ( null === $offer ) ? null : (array) $offer;
			$themes[] = array(
				'slug'                  => (string) $stylesheet,
				'name'                  => (string) $theme->get( 'Name' ),
				'version'               => (string) $theme->get( 'Version' ),
				'update_version'        => $offer && ! empty( $offer['new_version'] ) ? (string) $offer['new_version'] : null,
				'active'                => ( $stylesheet === $active || $stylesheet === $parent ),
				'auto_update'           => in_array( $stylesheet, $auto_themes, true ),
				'update_blocked_reason' => $offer ? self::blocked_reason( $offer ) : null,
			);
		}

		return array(
			'core'                => array(
				'version'              => (string) get_bloginfo( 'version' ),
				'update_version'       => $core['version'],
				'update_kind'          => $core['kind'],
				'minor_update_version' => $core['minor'],
			),
			'plugins'             => $plugins,
			'themes'              => $themes,
			'translation_updates' => count( wp_get_translation_updates() ),
			'partial'             => false,
		);
	}

	/**
	 * Checks that a backup ID names an existing backup of exactly this thing.
	 *
	 * @param mixed  $backup_id Backup file name.
	 * @param string $kind      plugin, theme, languages or db.
	 * @param string $target    Slug, or empty.
	 * @return true|WP_Error
	 */
	public static function require_backup( $backup_id, $kind, $target ) {
		$parts = FleetPress_Backups::parse_name( $backup_id );
		if ( null === $parts || $parts['kind'] !== $kind || $parts['target'] !== $target || is_wp_error( FleetPress_Backups::path( $backup_id ) ) ) {
			return new WP_Error( 'fleetpress_backup_required', __( 'FleetPress only updates after a backup of the same thing has been made.', 'fleetpress-connector' ), array( 'status' => 400 ) );
		}
		return true;
	}

	/**
	 * Builds the result of an update.
	 *
	 * @param bool        $success     Whether the new version is installed and the site loads.
	 * @param bool        $rolled_back Whether the old version was put back.
	 * @param string|null $from        Version before.
	 * @param string|null $to          Version after.
	 * @param string      $message     Plain description.
	 * @param string      $detail      Technical messages.
	 * @return array
	 */
	private static function result( $success, $rolled_back, $from, $to, $message, $detail ) {
		return array(
			'success'     => (bool) $success,
			'rolled_back' => (bool) $rolled_back,
			'from'        => $from,
			'to'          => $to,
			'message'     => $message,
			'detail'      => $detail,
		);
	}

	/**
	 * Updates a plugin or theme, checks that the site still loads, and puts the old
	 * version back from the given backup if it does not.
	 *
	 * @param string   $kind      plugin or theme.
	 * @param string   $slug      Slug.
	 * @param mixed    $backup_id The backup made just before, by the app.
	 * @param callable      $version   Returns the installed version.
	 * @param callable      $upgrade   Runs the upgrader with the given skin and returns its result.
	 * @param callable|null $settle    Runs right after the upgrade and before the site is checked,
	 *                                 to put things back the way they were (a plugin switched on again).
	 * @param bool          $no_backup The app was told by its user to update without a backup.
	 *                                 There is then nothing to roll back to, so the in-request
	 *                                 check is skipped; the app checks the site itself.
	 * @return array|WP_Error
	 */
	private static function update_with_rollback( $kind, $slug, $backup_id, callable $version, callable $upgrade, $settle = null, $no_backup = false ) {
		$ready  = self::filesystem_ready();
		$backup = $no_backup ? true : self::require_backup( $backup_id, $kind, $slug );
		if ( is_wp_error( $ready ) ) {
			return $ready;
		}
		if ( is_wp_error( $backup ) ) {
			return $backup;
		}
		self::prepare_for_long_work();

		$from      = call_user_func( $version );
		// Only trust the after-check if the site could check itself, and was fine, before.
		$can_check = ! $no_backup && self::loopback_works();
		$before    = $can_check ? self::loopback() : array( 'ok' => false );
		$skin      = new FleetPress_Upgrader_Skin();
		$outcome   = call_user_func( $upgrade, $skin );
		wp_clean_plugins_cache( false );
		wp_clean_themes_cache( false );
		if ( is_callable( $settle ) ) {
			// Before the check below, so that the check sees the site as visitors will.
			call_user_func( $settle );
		}
		$to     = call_user_func( $version );
		$detail = $skin->detail();

		if ( true !== $outcome || $skin->errors || $to === $from ) {
			if ( is_wp_error( $outcome ) ) {
				$detail = trim( $detail . "\n" . implode( "\n", $outcome->get_error_messages() ) );
			}
			return self::result( false, false, $from, $from, __( 'The update did not go through.', 'fleetpress-connector' ), $detail );
		}

		if ( $can_check && $before['ok'] ) {
			$after = self::loopback_after_change( WP_CONTENT_DIR );
			if ( $after['works'] && ! $after['ok'] ) {
				$restored = FleetPress_Backups::restore( $backup_id );
				$detail   = trim( $detail . "\n" . sprintf( 'The site answered %d after the update.', $after['status'] ) );
				if ( is_wp_error( $restored ) ) {
					return self::result( false, false, $from, $to, __( 'The update broke the site and the old version could not be put back.', 'fleetpress-connector' ), $detail );
				}
				wp_clean_plugins_cache( false );
				wp_clean_themes_cache( false );
				return self::result( false, true, $from, $to, __( 'The update broke the site, so the old version was put back.', 'fleetpress-connector' ), $detail );
			}
		}
		return self::result( true, false, $from, $to, __( 'Updated.', 'fleetpress-connector' ), $detail );
	}

	/**
	 * The plugin being switched back on after an update, and its backup, while that runs.
	 *
	 * @var array{file: string, backup: string}|null
	 */
	private static $activation_guard = null;

	/**
	 * Arms the guard that recovers from a new version failing while it is loaded.
	 *
	 * @param string $file      Plugin file.
	 * @param string $backup_id Backup of the version before the update; '' for none.
	 */
	private static function guard_activation( $file, $backup_id ) {
		static $registered = false;
		self::$activation_guard = array(
			'file'   => $file,
			'backup' => $backup_id,
		);
		if ( ! $registered ) {
			$registered = true;
			register_shutdown_function( array( __CLASS__, 'recover_failed_activation' ) );
		}
	}

	/**
	 * Runs when PHP shuts down. If the guard is still armed, switching the plugin back on
	 * killed the request: put the old version back and switch it on, so the site is as it
	 * was before the update.
	 */
	public static function recover_failed_activation() {
		$guard = self::$activation_guard;
		if ( null === $guard ) {
			return;
		}
		self::$activation_guard = null;
		if ( '' === $guard['backup'] ) {
			/* translators: %s: plugin file */
			FleetPress_Log::add( 'update', sprintf( __( 'The new version of %s failed to load. There was no backup, so it was left switched off.', 'fleetpress-connector' ), $guard['file'] ), false );
			return;
		}
		$restored = FleetPress_Backups::restore( $guard['backup'] );
		if ( is_wp_error( $restored ) ) {
			/* translators: %s: plugin file */
			FleetPress_Log::add( 'update', sprintf( __( 'The new version of %s failed to load and the old version could not be put back.', 'fleetpress-connector' ), $guard['file'] ), false );
			return;
		}
		$active = (array) get_option( 'active_plugins', array() );
		if ( ! in_array( $guard['file'], $active, true ) ) {
			$active[] = $guard['file'];
			update_option( 'active_plugins', $active );
		}
		/* translators: %s: plugin file */
		FleetPress_Log::add( 'update', sprintf( __( 'The new version of %s failed to load, so the old version was put back.', 'fleetpress-connector' ), $guard['file'] ) );
	}

	/**
	 * Makes sure WordPress knows about the update on offer for one plugin or theme.
	 *
	 * WordPress forgets its whole list of available updates every time it finishes an
	 * upgrade. Without this, the second update in a row would be answered with
	 * "already at the latest version".
	 *
	 * @param string $kind plugin or theme.
	 * @param string $key  Plugin file or theme folder name.
	 */
	private static function refresh_offer( $kind, $key ) {
		$updates = get_site_transient( 'plugin' === $kind ? 'update_plugins' : 'update_themes' );
		if ( is_object( $updates ) && isset( $updates->response[ $key ] ) ) {
			return;
		}
		if ( 'plugin' === $kind ) {
			wp_update_plugins();
		} else {
			wp_update_themes();
		}
	}

	/**
	 * Updates one plugin.
	 *
	 * @param mixed $slug      Plugin slug.
	 * @param mixed $backup_id Backup of this plugin.
	 * @param bool  $no_backup Update without a backup, as the app's user chose.
	 * @return array|WP_Error
	 */
	public static function update_plugin( $slug, $backup_id, $no_backup = false ) {
		if ( ! FleetPress_Backups::is_slug( $slug ) ) {
			return new WP_Error( 'fleetpress_invalid_slug', __( 'That is not a valid plugin name.', 'fleetpress-connector' ), array( 'status' => 400 ) );
		}
		$file = self::plugin_file( $slug );
		if ( null === $file ) {
			return new WP_Error( 'fleetpress_not_found', __( 'That plugin is not installed on this site.', 'fleetpress-connector' ), array( 'status' => 404 ) );
		}
		$was_active = is_plugin_active( $file );
		$version    = static function () use ( $file ) {
			$data = get_plugin_data( WP_PLUGIN_DIR . '/' . $file, false, false );
			return (string) $data['Version'];
		};
		return self::update_with_rollback(
			'plugin',
			$slug,
			$backup_id,
			$version,
			static function ( $skin ) use ( $file ) {
				self::refresh_offer( 'plugin', $file );
				$upgrader = new Plugin_Upgrader( $skin );
				return $upgrader->upgrade( $file );
			},
			// WordPress switches an active plugin off before updating it. Switch it back on
			// (quietly: it was already activated once) so the new version really runs.
			static function () use ( $file, $was_active, $backup_id, $no_backup ) {
				if ( $was_active && ! is_plugin_active( $file ) && file_exists( WP_PLUGIN_DIR . '/' . $file ) ) {
					// A new version that fails while loading ends this request right here,
					// before the check and rollback below. The guard puts things back then.
					self::guard_activation( $file, $no_backup ? '' : (string) $backup_id );
					activate_plugin( $file, '', false, true );
					self::$activation_guard = null;
				}
			},
			$no_backup
		);
	}

	/**
	 * Updates one theme.
	 *
	 * @param mixed $slug      Theme folder name.
	 * @param mixed $backup_id Backup of this theme.
	 * @param bool  $no_backup Update without a backup, as the app's user chose.
	 * @return array|WP_Error
	 */
	public static function update_theme( $slug, $backup_id, $no_backup = false ) {
		if ( ! FleetPress_Backups::is_slug( $slug ) || ! wp_get_theme( $slug )->exists() ) {
			return new WP_Error( 'fleetpress_not_found', __( 'That theme is not installed on this site.', 'fleetpress-connector' ), array( 'status' => 404 ) );
		}
		return self::update_with_rollback(
			'theme',
			$slug,
			$backup_id,
			static function () use ( $slug ) {
				wp_clean_themes_cache( false );
				return (string) wp_get_theme( $slug )->get( 'Version' );
			},
			static function ( $skin ) use ( $slug ) {
				self::refresh_offer( 'theme', $slug );
				$upgrader = new Theme_Upgrader( $skin );
				return $upgrader->upgrade( $slug );
			},
			null,
			$no_backup
		);
	}

	/**
	 * Updates WordPress itself. Needs a database backup made just before.
	 *
	 * @param mixed $policy    `minor` (security and maintenance releases) or `major` (any).
	 * @param mixed $backup_id Database backup.
	 * @return array|WP_Error
	 */
	public static function update_core( $policy, $backup_id ) {
		$ready  = self::filesystem_ready();
		$backup = self::require_backup( $backup_id, 'db', '' );
		if ( is_wp_error( $ready ) ) {
			return $ready;
		}
		if ( is_wp_error( $backup ) ) {
			return $backup;
		}
		self::prepare_for_long_work();
		wp_version_check();

		$from   = (string) get_bloginfo( 'version' );
		$offers = self::core_offers();
		$wanted = ( 'major' === $policy ) ? $offers['version'] : ( ( 'minor' === $offers['kind'] ) ? $offers['version'] : $offers['minor'] );
		if ( null === $wanted ) {
			return self::result( true, false, $from, $from, __( 'WordPress was already up to date.', 'fleetpress-connector' ), '' );
		}
		$update = null;
		foreach ( (array) get_core_updates() as $candidate ) {
			if ( isset( $candidate->version, $candidate->response ) && $candidate->version === $wanted && 'upgrade' === $candidate->response ) {
				$update = $candidate;
				break;
			}
		}
		if ( null === $update ) {
			return self::result( false, false, $from, $from, __( 'WordPress could not be updated.', 'fleetpress-connector' ), 'The update offer disappeared.' );
		}

		$skin     = new FleetPress_Upgrader_Skin();
		$upgrader = new Core_Upgrader( $skin );
		$outcome  = $upgrader->upgrade( $update );
		$detail   = $skin->detail();
		if ( is_wp_error( $outcome ) || ! $outcome ) {
			if ( is_wp_error( $outcome ) ) {
				$detail = trim( $detail . "\n" . implode( "\n", $outcome->get_error_messages() ) );
			}
			return self::result( false, false, $from, $from, __( 'WordPress could not be updated.', 'fleetpress-connector' ), $detail );
		}
		// The new files may need the database tables brought up to date. This request still
		// runs the old code, so that is done by the app's next request (see /update/core/database).
		return self::result( true, false, $from, (string) $outcome, __( 'WordPress was updated.', 'fleetpress-connector' ), $detail );
	}

	/**
	 * Brings the database tables up to date after a core update. Runs in its own request,
	 * so that it uses the new WordPress code.
	 *
	 * @return array
	 */
	public static function upgrade_database() {
		require_once ABSPATH . 'wp-admin/includes/upgrade.php';
		wp_upgrade();
		return array( 'db_version' => (int) get_option( 'db_version' ) );
	}

	/**
	 * Updates translations.
	 *
	 * @return array|WP_Error
	 */
	public static function update_translations() {
		$ready = self::filesystem_ready();
		if ( is_wp_error( $ready ) ) {
			return $ready;
		}
		self::prepare_for_long_work();
		$skin     = new FleetPress_Upgrader_Skin();
		$upgrader = new Language_Pack_Upgrader( $skin );
		$outcome  = $upgrader->bulk_upgrade();
		$failed   = is_wp_error( $outcome ) || $skin->errors;
		return self::result( ! $failed, false, null, null, $failed ? __( 'Some translations could not be updated.', 'fleetpress-connector' ) : __( 'Translations are up to date.', 'fleetpress-connector' ), $skin->detail() );
	}

	/**
	 * Installs (or replaces) a plugin from zip bytes sent by the app.
	 *
	 * @param string $bytes    The zip file's contents.
	 * @param bool   $activate Whether to switch the plugin on afterwards.
	 * @return array|WP_Error
	 */
	public static function install_zip( $bytes, $activate ) {
		$ready = self::filesystem_ready();
		if ( is_wp_error( $ready ) ) {
			return $ready;
		}
		if ( '' === $bytes || 'PK' !== substr( $bytes, 0, 2 ) ) {
			return new WP_Error( 'fleetpress_invalid_zip', __( 'That file is not a plugin zip.', 'fleetpress-connector' ), array( 'status' => 400 ) );
		}
		self::prepare_for_long_work();
		$temp = wp_tempnam( 'fleetpress-plugin.zip' );
		// phpcs:ignore WordPress.WP.AlternativeFunctions.file_system_operations_file_put_contents -- A temporary file made by wp_tempnam().
		if ( ! $temp || false === file_put_contents( $temp, $bytes ) ) {
			return new WP_Error( 'fleetpress_failed', __( 'The site could not save the plugin file.', 'fleetpress-connector' ), array( 'status' => 500 ) );
		}
		// Replacing a plugin that is already installed is a change: back it up first.
		$existing = self::zip_plugin_folder( $temp );
		if ( null !== $existing && is_dir( WP_PLUGIN_DIR . '/' . $existing ) ) {
			$backup = FleetPress_Backups::create( 'plugin', $existing );
			if ( is_wp_error( $backup ) ) {
				// phpcs:ignore WordPress.PHP.NoSilencedErrors.Discouraged, WordPress.WP.AlternativeFunctions.unlink_unlink -- Our own temporary file.
				@unlink( $temp );
				return new WP_Error( 'fleetpress_backup_failed', __( 'The plugin that is already installed could not be backed up, so it was not replaced.', 'fleetpress-connector' ), array( 'status' => 500 ) );
			}
		}
		$skin     = new FleetPress_Upgrader_Skin();
		$upgrader = new Plugin_Upgrader( $skin );
		$outcome  = $upgrader->install( $temp, array( 'overwrite_package' => true ) );
		// phpcs:ignore WordPress.PHP.NoSilencedErrors.Discouraged, WordPress.WP.AlternativeFunctions.unlink_unlink -- The upgrader usually removes it already.
		@unlink( $temp );
		wp_clean_plugins_cache( false );
		$file    = ( true === $outcome ) ? $upgrader->plugin_info() : false;
		$success = ( true === $outcome ) && $file && ! $skin->errors;
		if ( $success && $activate && ! is_plugin_active( $file ) ) {
			$activated = activate_plugin( $file );
			$success   = ! is_wp_error( $activated );
		}
		return self::result( $success, false, null, null, $success ? __( 'The plugin was installed.', 'fleetpress-connector' ) : __( 'The plugin could not be installed.', 'fleetpress-connector' ), $skin->detail() );
	}

	/**
	 * The plugin folder a plugin zip installs into: its single top-level folder.
	 *
	 * @param string $zip Path to the zip.
	 * @return string|null Null when the zip has no single, valid top-level folder.
	 */
	public static function zip_plugin_folder( $zip ) {
		if ( ! class_exists( 'ZipArchive' ) ) {
			return null;
		}
		$archive = new ZipArchive();
		if ( true !== $archive->open( $zip ) ) {
			return null;
		}
		$folders = array();
		for ( $i = 0; $i < $archive->numFiles; $i++ ) { // phpcs:ignore WordPress.NamingConventions.ValidVariableName.UsedPropertyNotSnakeCase -- ZipArchive API.
			$name = (string) $archive->getNameIndex( $i );
			$top  = strtok( $name, '/' );
			if ( false !== $top && false !== strpos( $name, '/' ) ) {
				$folders[ $top ] = true;
			}
		}
		$archive->close();
		if ( 1 !== count( $folders ) ) {
			return null;
		}
		$folder = (string) key( $folders );
		return FleetPress_Backups::is_slug( $folder ) ? $folder : null;
	}
}

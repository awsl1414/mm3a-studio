/* MOONDROP MM3A 1.2.5 原厂符号地址表（唯一对应 firmware/baselines/manifest.json 基线 1.2.5） */

/* RAM 重定位休眠路径（XCOD 0x03400..0x0AFFF -> RAM 0x00024000..0x0002BBFF） */
stock_sleep_resume         = 0x000244E2;
stock_sleep_exit           = 0x00024524;
stock_vol_do_resume        = 0x00024682;
stock_vol_do_entry         = 0x00024648;
stock_vol_busy_check       = 0x000247F0;
stock_rt_thread_mdelay     = 0x00026FE0;
stock_ble_link_ready       = 0x0002B0D8;
rom_msg_enqueue            = 0x000840B4;

/* USB HID 0x4B 分发器与 UAC 音量/静音 */
stock_uac_set_cur_max_chk  = 0x1000CE50;
stock_uac_set_cur_reject   = 0x1000CE7E;
stock_uac_mute             = 0x1000C014;
stock_hid_hi_fallthrough   = 0x1000C07A;
stock_hid_return           = 0x1000C098;
stock_hid_post_794         = 0x1000C11A;
stock_hid_send             = 0x1000C17E;
stock_hid_09_handler       = 0x1000C1AC;
stock_hid_2e_write         = 0x1000C446;

/* 双 ACM8625S 位操作 I2C 原语、写寄存器、静音与重初始化 */
stock_i2c_wait_ack         = 0x1001D3F8;
stock_i2c_send_nack        = 0x1001D462;
stock_i2c_start            = 0x1001D4C4;
stock_i2c_stop             = 0x1001D53C;
stock_i2c_write_byte       = 0x1001D58E;
stock_i2c_read_byte        = 0x1001D61C;
stock_acm_i2s_reinit       = 0x1001D6DA;
stock_acm_i2s_reinit_tail  = 0x1001D6E2;
stock_acm_dirty_tail       = 0x1001D71E;
stock_acm_i2c_write_reg    = 0x1001D77C;
stock_acm_mute             = 0x1001D92C;
stock_acm_unmute           = 0x1001D964;
stock_acm_init_all         = 0x1001D99C;

/* 主循环、msg 0x794、背景保活与模式切换 */
stock_msg794_done          = 0x1001DF5C;
stock_mode_resume          = 0x1001E4EE;
stock_shared_init          = 0x1001EB06;
stock_shared_cleanup       = 0x1001EB30;
stock_exit_rest            = 0x1001EC5C;
stock_exit_done            = 0x1001EC98;
stock_usb_compare_request  = 0x1001EE4E;
stock_hid09_get_resume     = 0x1001FE38;
stock_hid09_epilogue       = 0x1001FEE0;
stock_hid09_set_resume     = 0x1001FF0A;
stock_hid09_post_794       = 0x1001FF5E;

/* 音量、DSP、BLE OTA、队列与 NVRAM */
stock_aux_get_ch           = 0x10020C28;
stock_aux_adc_enable       = 0x10020E74;
stock_change_vol_resume    = 0x10020FC8;
stock_bsp_set_volume       = 0x10021020;
stock_eq_apply             = 0x100215C0;
stock_ota_cb_resume        = 0x100216BA;
stock_queue_resume         = 0x1002186E;
stock_ota_disc_cleanup     = 0x100219CE;
stock_app_pump             = 0x10021ACC;
stock_cleanup_ui           = 0x10021FC2;
stock_classic_cb_resume    = 0x1002264C;
stock_mp3_play_resume      = 0x100236E2;
stock_mp3_play_vol_set     = 0x100236EA;
stock_mp3_play_restore     = 0x1002377A;
stock_i2s_exit             = 0x10023DF4;
stock_i2s_cfg_init         = 0x10023ECA;
stock_eq_cm_save           = 0x100249A4;
stock_prompt_nvram_load    = 0x10024B30;
stock_peq_calc_biquad      = 0x10026178;
stock_peq_fnorm_div        = 0x100268CA;
stock_peq_fnorm_skip       = 0x100268D2;
stock_peq_fs48_resume      = 0x10026986;
stock_peq_floatsidf        = 0x1008E118;
stock_peq_cm_save          = 0x10026996;
stock_peq_cm_load          = 0x100269AE;
stock_dac_spr_set          = 0x10027022;
stock_dac_spr_set_body     = 0x10027026;
stock_audio_i2s_reset      = 0x100270EC;
stock_dac_clk_en           = 0x10028A30;
stock_gaia_send            = 0x10027850;
stock_gaia_f5_send         = 0x10027F08;
stock_gaia_f5_ret0         = 0x10027F0E;
stock_gaia_f5_0a05_page0   = 0x10027F8C;
stock_gaia_done            = 0x100281A0;
stock_gaia_dispatch        = 0x10028176;
stock_gaia_dispatch_resume = 0x100281B4;
stock_led_rgb_commit       = 0x100284C0;
stock_led_update           = 0x10028560;
stock_dac_dvol             = 0x1002DACE;
stock_bt_send_msg          = 0x1002F5B0;
stock_cm_sync              = 0x100307B8;
stock_cm_read              = 0x10030868;
stock_cm_write             = 0x100308CA;
stock_spdif_rx_enable      = 0x100345A2;
stock_spdif_exit_hw        = 0x10034A9A;
stock_usb_uac_stop         = 0x10089910;
stock_vol_q15_table        = 0x1009282C;
stock_peq_flat_10bands     = 0x10093088;

/* BLE ATT 与蓝牙栈 v2.1 控制接口 */
stock_hci_set_scan_enable  = 0x100476EC;
stock_bt_latency_get       = 0x10055106;
stock_bt_acl_count         = 0x100561C2;
stock_att_write_resume     = 0x100590C0;
stock_bt_conn_state        = 0x1005D9BE;
stock_bt_link_count        = 0x1005D9D6;
stock_bt_clear_pdl_nvram   = 0x1005E1B4;
stock_bt_clear_pdl         = 0x1005E1CC;
stock_bt_game_get          = 0x1005E292;
stock_bt_stack_init        = 0x1005E386;
stock_bt_disconnect_acl    = 0x1005E3E6;
stock_bt_set_scan          = 0x1005E4F0;
stock_audio_suspend        = 0x1005E4FA;
stock_bt_multipoint_apply  = 0x1005E66C;
stock_advertise_guarded    = 0x1005E9A4;

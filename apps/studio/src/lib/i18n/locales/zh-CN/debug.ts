export const debug = {
  ampBus: {
    title: '双 ACM8625S 功放总线诊断',
    mappingSubtitle: (rightAddr: string, leftAddr: string) =>
      `硬件映射：${rightAddr} = 右声道 / 主箱 (Right / Master) · ${leftAddr} = 左声道 / 副箱 (Left / Slave)`,
    filterAll: '全部总线',
    columns: {
      i2cAddress: 'I2C 地址',
      channelRole: '声道 / 角色',
      register: '寄存器',
      field: '字段',
      value: '值',
      description: '说明',
    },
    lockedTopologyTitle: '只读硬件拓扑与协议约束已锁定',
    lockedTopologyBody:
      '左右声道反转通过 Page 0x04 输入混音器安全交换，严禁单独反相 Ch1 高音或 Ch2 低音（保护 2.5 kHz 4阶二分频单元）。需查看实时寄存器遥测请连接刷有 v2-debug 轨道的真机并点击右侧回读按钮。',
    crossoverWarningTitle: '分频相位硬件安全红线：严禁单独反相 Ch1 高音或 Ch2 低音！',
    crossoverWarningBody:
      'MM3A 采用双 ACM8625S（0x58 右主 / 0x5C 左副）2.5 kHz 4 阶有源电子二分频。单独改写单路输出极性将引发严重分频陷波或高音单元受损；左右互换仅允许经 Page 0x04 (0x20..0x2F) 输入混音器成对交换。',
    requiresDebugTitle: '当前未运行 v2-debug 调试轨道',
    requiresDebugBody:
      '受控双 ACM8625S I2C 读写与只读 RAM/NVRAM 快照仅在 v2-debug 固件下开放。请前往「固件与刷写」经 BLE FF15 刷入 v2-debug（或在开发预览顶部切换至 v2-debug 体验）。',
    goToFirmwareButton: '前往固件与刷写',
    i2cFormTitle: '受控 ACM8625S I2C 寄存器读写（0x58 右主 / 0x5C 左副）',
    busLabel: '功放总线地址',
    busRightMaster: '0x58（右声道 / 主箱）',
    busLeftSlave: '0x5C（左声道 / 副箱）',
    pageLabel: 'Page (0x00–0xFF)',
    regLabel: 'Reg (0x00–0xFF)',
    valueLabel: '写入值 (0x00–0xFF)',
    readButton: '读取寄存器',
    writeButton: '写入寄存器',
    ramSnapshotTitle: '只读 RAM / NVRAM 诊断快照',
    captureRamButton: '抓取 RAM 快照',
    ramEmptyHint:
      '点击「抓取 RAM 快照」获取当前 NVRAM Page 0、v2_cfg CRC-8、标志位与蓝牙遥测寄存器。',
    ramFields: {
      capturedAt: '捕获时间',
      nvramHex: 'NVRAM Page 0 (0xC0..0xCF)',
      crc8: 'v2_cfg_t CRC-8',
      flags: 'v2_flags 位图',
      btTelemetry: '蓝牙链路遥测',
    },
  },
  hidSummary: {
    title: 'USB HID 0x4B 诊断摘要',
    usbVidPid: 'USB VID:PID',
    hidReportIdLen: 'USB HID 报告 ID / 长度',
    rightMasterAmp: '右声道 / 主箱功放',
    leftSlaveAmp: '左声道 / 副箱功放',
    nvramOffset: 'NVRAM v2_cfg_t 偏移',
    fotContainerPid: '.fot 容器 / PID',
    flashGuardLabel: 'Flash 磨损防护 (ADR-002)',
    flashGuardLocked: '已硬锁止 (原厂)',
    flashGuardZeroWear: '零磨损 (v2)',
    readbackButton: '触发一次 HID 0x4B 状态回读',
  },
  logs: {
    title: '实时通信与防护日志',
    clearButton: '清空',
    emptyPrompt: '暂无调试记录，操作任意控制项即可产生实时通信回执',
  },
} as const;

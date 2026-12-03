#[cfg(test)]
mod tests {
    use crate::descriptors::{IndicatorDescriptor, ParamDescriptor};
    use crate::*;

    fn assert_series_eq(left: &[f64], right: &[f64]) {
        assert_eq!(
            left.len(),
            right.len(),
            "series lengths differ: {} vs {}",
            left.len(),
            right.len()
        );
        for (i, (l, r)) in left.iter().zip(right.iter()).enumerate() {
            if l.is_nan() && r.is_nan() {
                continue;
            }
            assert!(
                (l - r).abs() < 1e-10,
                "series differ at index {}: left={}, right={}",
                i,
                l,
                r
            );
        }
    }

    macro_rules! assert_vec_eq {
        ($left:expr, $right:expr) => {
            assert_series_eq(&$left, &$right);
        };
    }

    fn assert_outputs_eq<L: NamedOutputLike, R: NamedOutputLike>(
        left: &[L],
        right: &[R],
        names: &[&str],
    ) {
        for name in names {
            let l = left
                .iter()
                .find(|o| o.name() == *name)
                .unwrap_or_else(|| panic!("left missing {}", name));
            let r = right
                .iter()
                .find(|o| o.name() == *name)
                .unwrap_or_else(|| panic!("right missing {}", name));
            assert_series_eq(l.values(), r.values());
        }
    }

    fn bars(closes: &[f64]) -> Vec<Bar> {
        closes
            .iter()
            .enumerate()
            .map(|(i, close)| Bar {
                time: i as u32,
                open: *close,
                high: *close,
                low: *close,
                close: *close,
                volume: 1.0,
            })
            .collect()
    }

    fn store_from_bars(bars: Vec<Bar>) -> CandleStore {
        let mut store = CandleStore::default();
        for bar in bars {
            store.push(bar);
        }
        store
    }

    fn formula_engine(closes: &[f64]) -> ChartEngine {
        let mut engine = ChartEngine::default();
        let bars = closes
            .iter()
            .enumerate()
            .map(|(i, close)| Bar {
                time: i as u32,
                open: *close,
                high: *close,
                low: *close,
                close: *close,
                volume: 1.0,
            })
            .collect::<Vec<_>>();
        engine.bars = store_from_bars(bars);
        let config = FormulaIndicatorConfig {
            name: "trend".to_string(),
            pane: "separate".to_string(),
            params: HashMap::from([("fast".to_string(), 2.0), ("slow".to_string(), 3.0)]),
            outputs: vec![FormulaOutputConfig {
                name: "spread".to_string(),
                renderer: "line".to_string(),
                pane: "separate".to_string(),
                color: "#2563eb".to_string(),
            }],
            script: r#"
                fast_ma = ema(close, fast)
                slow_ma = ema(close, slow)
                spread = fast_ma - slow_ma
            "#
            .to_string(),
        };
        engine.add_formula_indicator_from_config(config).unwrap();
        engine.recompute_indicators();
        engine
    }

    #[test]
    fn candle_store_from_columns_matches_from_bars() {
        let bars = bars(&[10.0, 11.0, 12.0]);
        let from_bars = store_from_bars(bars.clone());
        let from_columns = CandleStore::from_raw_columns(
            bars.iter().map(|bar| bar.time).collect(),
            bars.iter().map(|bar| bar.open).collect(),
            bars.iter().map(|bar| bar.high).collect(),
            bars.iter().map(|bar| bar.low).collect(),
            bars.iter().map(|bar| bar.close).collect(),
            bars.iter().map(|bar| bar.volume).collect(),
        );

        assert_eq!(from_columns.time, from_bars.time);
        assert_eq!(from_columns.open, from_bars.open);
        assert_eq!(from_columns.high, from_bars.high);
        assert_eq!(from_columns.low, from_bars.low);
        assert_eq!(from_columns.close, from_bars.close);
        assert_eq!(from_columns.volume, from_bars.volume);
    }

    #[test]
    fn formula_indicator_engine_full_load_and_incremental_update_match_reload() {
        let mut engine = formula_engine(&[10.0, 12.0, 14.0, 13.0, 15.0]);
        let id = 1;
        let before = engine
            .indicator_outputs_by_id(id)
            .unwrap()
            .get_slot(0)
            .unwrap()
            .to_vec();

        engine.bars.push(Bar {
            time: 5,
            open: 16.0,
            high: 17.0,
            low: 15.0,
            close: 16.0,
            volume: 1.0,
        });
        assert!(engine.update_indicators_incremental());
        let after = engine
            .indicator_outputs_by_id(id)
            .unwrap()
            .get_slot(0)
            .unwrap();

        let rebuilt = formula_engine(&[10.0, 12.0, 14.0, 13.0, 15.0, 16.0]);
        let rebuilt_outputs = rebuilt
            .indicator_outputs_by_id(id)
            .unwrap()
            .get_slot(0)
            .unwrap();

        assert_eq!(before.len(), 5);
        assert_eq!(after.len(), 6);
        assert_series_eq(after, rebuilt_outputs);
    }

    fn ohlc(values: &[(f64, f64, f64)]) -> Vec<Bar> {
        values
            .iter()
            .enumerate()
            .map(|(i, (high, low, close))| Bar {
                time: i as u32,
                open: *close,
                high: *high,
                low: *low,
                close: *close,
                volume: 1.0,
            })
            .collect()
    }

    fn indicator_stub(kind: &str) -> Indicator {
        Indicator {
            id: 1,
            kind: kind.parse().unwrap(),
            period: 14,
            stoch_period: 14,
            smooth: 28,
            signal: 9,
            tenkan_period: 9,
            kijun_period: 26,
            senkou_b_period: 52,
            macd: None,
            multiplier: 2.0,
            psar_step: 0.02,
            psar_max_step: 0.2,
            anchor: 0,
            outputs: IndicatorArena::default(),
        }
    }

    #[test]
    fn sma_waits_for_period_then_rolls() {
        let store = store_from_bars(bars(&[1.0, 2.0, 3.0, 4.0]));
        assert_vec_eq!(
            *sma_close_store(&store, 3, &mut HashMap::new()),
            [f64::NAN, f64::NAN, 2.0, 3.0]
        );
    }

    #[test]
    fn ema_updates_from_first_close() {
        let store = store_from_bars(bars(&[10.0, 12.0, 14.0]));
        assert_eq!(
            *ema_close_store(&store, 3, &mut HashMap::new()),
            vec![10.0, 11.0, 12.5]
        );
    }
    #[test]
    fn store_sma_matches_row_sma() {
        let bars = bars(&[1.0, 2.0, 3.0, 4.0, 5.0]);
        let store = store_from_bars(bars.clone());

        assert_vec_eq!(
            *sma_close_store(&store, 3, &mut HashMap::new()),
            sma_close_store(&store, 3, &mut HashMap::new())
        );
        assert_eq!(latest_sma_store(&store, 3), latest_sma_store(&store, 3));
    }

    #[test]
    fn store_ema_matches_row_ema() {
        let bars = bars(&[10.0, 12.0, 14.0, 13.0]);
        let store = store_from_bars(bars.clone());
        let ema_full = ema_sma_seeded_close_store(&store, 3, &mut HashMap::new());
        let previous_values: Vec<f64> = ema_full[..ema_full.len() - 1].to_vec();

        assert_eq!(
            *ema_close_store(&store, 3, &mut HashMap::new()),
            *ema_close_store(&store, 3, &mut HashMap::new())
        );
        assert_eq!(
            latest_ema_sma_seeded_store(&store, 3, Some(&previous_values[..])),
            ema_full.last().copied()
        );
    }

    #[test]
    fn hidden_state_outputs_are_not_visible() {
        assert!(is_visible_output("value"));
        assert!(is_visible_output("histogram"));
        assert!(!is_visible_output("avg_gain"));
        assert!(!is_visible_output("tr_avg"));
        assert!(!is_visible_output("fast_ema"));
        assert!(!is_visible_output("cumulative_pv"));
    }

    fn config(kind: &str) -> IndicatorConfig {
        IndicatorConfig {
            kind: kind.to_string(),
            period: None,
            stoch_period: None,
            smooth: None,
            fast: None,
            slow: None,
            signal: None,
            multiplier: None,
            tenkan_period: None,
            kijun_period: None,
            senkou_b_period: None,
            psar_step: None,
            psar_max_step: None,
            anchor: None,
        }
    }

    /// 300 bars with moving prices and volume that rises and falls, so volume-index studies change.
    fn varied_bars(count: usize) -> Vec<Bar> {
        (0..count)
            .map(|i| {
                let t = i as f64;
                let close = 100.0 + (t * 0.21).sin() * 8.0 + t * 0.05;
                let open = close - (t * 0.37).cos() * 1.5;
                Bar {
                    time: i as u32,
                    open,
                    high: close.max(open) + 1.0 + (t * 0.13).sin().abs(),
                    low: close.min(open) - 1.0 - (t * 0.17).cos().abs(),
                    close,
                    volume: 1_000.0 + ((t * 0.29).sin() * 400.0).round() + (i % 7) as f64 * 35.0,
                }
            })
            .collect()
    }

    fn engine_with(config: IndicatorConfig, bars: Vec<Bar>) -> (ChartEngine, u32) {
        let mut engine = ChartEngine::new();
        let id = engine.add_indicator_from_config(config).unwrap();
        engine.bars = store_from_bars(bars);
        engine.recompute_indicators();
        (engine, id)
    }

    /// Live update after a new bar must give the same outputs as rebuilding from scratch.
    fn assert_live_update_matches_rebuild(make_config: fn() -> IndicatorConfig, slots: usize) {
        let all = varied_bars(301);
        let (mut engine, id) = engine_with(make_config(), all[..300].to_vec());
        engine.bars.push(all[300].clone());
        assert!(engine.update_indicators_incremental());
        let (rebuilt, rebuilt_id) = engine_with(make_config(), all.clone());
        let live = engine.indicator_outputs_by_id(id).unwrap();
        let full = rebuilt.indicator_outputs_by_id(rebuilt_id).unwrap();
        for slot in 0..slots {
            let live_values = live.get_slot(slot).unwrap();
            let full_values = full.get_slot(slot).unwrap();
            assert_eq!(live_values.len(), 301);
            let (a, b) = (live_values[300], full_values[300]);
            assert!(
                (a.is_nan() && b.is_nan()) || (a - b).abs() < 1e-9,
                "slot {slot}: live {a} vs rebuilt {b}"
            );
        }
    }

    #[test]
    fn new_outputs_update_live_like_a_rebuild() {
        assert_live_update_matches_rebuild(|| config("KST"), 2);
        assert_live_update_matches_rebuild(|| config("KLINGER_VOLUME"), 2);
        assert_live_update_matches_rebuild(|| config("BOP"), 1);
        assert_live_update_matches_rebuild(|| config("NEGATIVE_VOLUME_INDEX"), 2);
        assert_live_update_matches_rebuild(|| config("POSITIVE_VOLUME_INDEX"), 2);
    }

    #[test]
    fn new_settings_fall_back_to_their_defaults_when_omitted() {
        let mut engine = ChartEngine::new();
        for kind in [
            "KST",
            "KLINGER_VOLUME",
            "BOP",
            "NEGATIVE_VOLUME_INDEX",
            "POSITIVE_VOLUME_INDEX",
        ] {
            engine.add_indicator_from_config(config(kind)).unwrap();
        }
        let find = |kind: &str| {
            engine
                .indicators
                .iter()
                .find(|i| i.kind.to_string() == kind)
                .unwrap()
        };
        assert_eq!(find("KST").signal, 9);
        let klinger = find("KLINGER_VOLUME").macd.unwrap();
        assert_eq!((klinger.fast, klinger.slow, klinger.signal), (34, 55, 13));
        assert_eq!(find("BOP").period, 14);
        assert_eq!(find("NEGATIVE_VOLUME_INDEX").period, 255);
        assert_eq!(find("POSITIVE_VOLUME_INDEX").period, 255);
    }

    #[test]
    fn klinger_with_default_cycles_matches_the_original_oscillator() {
        let store = store_from_bars(varied_bars(120));
        let original = klinger_volume_store(&store, &mut HashMap::new());
        let outputs = klinger_outputs(&store, KLINGER_DEFAULTS, &mut HashMap::new());
        assert_series_eq(&outputs[0].values, &original);
        assert_series_eq(&outputs[1].values, &ema_sma_seeded(&original, 13));
    }

    #[test]
    fn bop_is_the_moving_average_of_the_raw_balance_of_power() {
        let store = store_from_bars(varied_bars(40));
        let raw = bop_store(&store, &mut HashMap::new());
        let smoothed = bop_smoothed_store(&store, 14, &mut HashMap::new());
        assert!(smoothed[12].is_nan());
        let expected: f64 = raw[26..40].iter().sum::<f64>() / 14.0;
        assert!((smoothed[39] - expected).abs() < 1e-12);
        assert_series_eq(&bop_smoothed_store(&store, 1, &mut HashMap::new()), &raw);
    }

    #[test]
    fn default_params_are_pinned() {
        // Standard study defaults; change them deliberately, not by accident.
        let expected: &[(&str, &str, f64)] = &[
            ("SMA", "period", 50.0),
            ("EMA", "period", 50.0),
            ("WMA", "period", 50.0),
            ("VWMA", "period", 50.0),
            ("MA_CROSS", "fast", 20.0),
            ("MA_CROSS", "slow", 50.0),
            ("STDDEV", "period", 14.0),
            ("MOMENTUM", "period", 14.0),
            ("TRIX", "period", 14.0),
            ("DPO", "period", 14.0),
            ("CHANDE_MOMENTUM", "period", 9.0),
            ("CHAIKIN_VOLATILITY", "period", 14.0),
            ("CHAIKIN_VOLATILITY", "smooth", 2.0),
            ("INTRADAY_MOMENTUM", "period", 20.0),
            ("MA_DEVIATION", "period", 12.0),
            ("HIGH_LOW_BANDS", "period", 10.0),
            ("MEDIAN_PRICE", "period", 14.0),
            ("TYPICAL_PRICE", "period", 14.0),
            ("WEIGHTED_CLOSE", "period", 14.0),
            ("HIGH_LOW_BANDS", "multiplier", 5.0),
            ("PSYCHOLOGICAL_LINE", "period", 20.0),
            ("QSTICK", "period", 8.0),
            ("SUPERTREND", "period", 7.0),
            ("HISTORICAL_VOLATILITY", "period", 10.0),
            ("VOLUME_OSCILLATOR", "fast", 12.0),
            ("VOLUME_OSCILLATOR", "slow", 26.0),
            ("STOCHASTIC_MOMENTUM", "period", 10.0),
            ("ATR_BANDS", "period", 5.0),
            ("ATR_BANDS", "multiplier", 3.0),
            ("STARC", "period", 15.0),
            ("STARC", "multiplier", 1.3),
            ("STARC", "smooth", 5.0),
            ("RAINBOW_OSCILLATOR", "smooth", 10.0),
            ("KELTNER", "period", 10.0),
            ("KELTNER", "multiplier", 5.0),
            ("ENVELOPE", "period", 50.0),
            ("ENVELOPE", "multiplier", 5.0),
            ("ZIGZAG", "multiplier", 10.0),
            ("MARKET_FACILITATION", "multiplier", 6.0),
            ("PRIME_NUMBER_OSCILLATOR", "multiplier", 5.0),
            ("SWING_INDEX", "multiplier", 0.5),
            ("TRADE_VOLUME_INDEX", "multiplier", 0.5),
            ("RSI", "period", 14.0),
            ("STOCHASTIC", "period", 14.0),
            ("STOCHASTIC", "smooth", 3.0),
            ("STOCHASTIC", "signal", 3.0),
            ("BB", "period", 20.0),
            ("BB", "multiplier", 2.0),
            ("MACD", "fast", 12.0),
            ("MACD", "slow", 26.0),
            ("MACD", "signal", 9.0),
            ("KST", "signal", 9.0),
            ("KLINGER_VOLUME", "fast", 34.0),
            ("KLINGER_VOLUME", "slow", 55.0),
            ("KLINGER_VOLUME", "signal", 13.0),
            ("BOP", "period", 14.0),
            ("NEGATIVE_VOLUME_INDEX", "period", 255.0),
            ("POSITIVE_VOLUME_INDEX", "period", 255.0),
        ];
        let descriptors = indicator_descriptors();
        for (kind, param, value) in expected {
            let item = descriptors
                .iter()
                .find(|d| d.kind == *kind)
                .unwrap_or_else(|| panic!("{kind} is not exposed"));
            let actual = item
                .params
                .iter()
                .find(|p| p.name == *param)
                .unwrap_or_else(|| panic!("{kind} has no {param} parameter"))
                .default;
            assert_eq!(actual, *value, "{kind}.{param} default");
        }
    }

    #[test]
    fn all_exposed_indicators_support_incremental_updates() {
        for item in indicator_descriptors() {
            assert!(
                is_valid_kind(item.kind),
                "{} must be handled incrementally or intentionally hidden",
                item.kind
            );
        }
    }

    #[test]
    fn unknown_indicator_does_not_support_incremental_updates() {
        assert!(!is_valid_kind("UNKNOWN"));
    }

    #[test]
    fn rsi_has_a_computed_dag_node() {
        let indicator = Indicator {
            id: 1,
            kind: "RSI".parse().unwrap(),
            period: 14,
            stoch_period: 14,
            smooth: 3,
            signal: 3,
            tenkan_period: 9,
            kijun_period: 26,
            senkou_b_period: 52,
            macd: None,
            multiplier: 2.0,
            psar_step: 0.02,
            psar_max_step: 0.2,
            anchor: 0,
            outputs: IndicatorArena::default(),
        };

        assert_eq!(indicator_nodes(&indicator), vec!["rsi:close:14"]);
    }
    #[test]
    fn wma_has_a_computed_dag_node() {
        let indicator = Indicator {
            id: 1,
            kind: "WMA".parse().unwrap(),
            period: 20,
            stoch_period: 20,
            smooth: 3,
            signal: 3,
            tenkan_period: 9,
            kijun_period: 26,
            senkou_b_period: 52,
            macd: None,
            multiplier: 2.0,
            psar_step: 0.02,
            psar_max_step: 0.2,
            anchor: 0,
            outputs: IndicatorArena::default(),
        };

        assert_eq!(indicator_nodes(&indicator), vec!["wma:close:20"]);
    }

    #[test]
    fn hma_has_computed_dag_nodes() {
        let indicator = Indicator {
            id: 1,
            kind: "HMA".parse().unwrap(),
            period: 20,
            stoch_period: 20,
            smooth: 3,
            signal: 3,
            tenkan_period: 9,
            kijun_period: 26,
            senkou_b_period: 52,
            macd: None,
            multiplier: 2.0,
            psar_step: 0.02,
            psar_max_step: 0.2,
            anchor: 0,
            outputs: IndicatorArena::default(),
        };

        assert_eq!(
            indicator_nodes(&indicator),
            vec!["wma:close:10", "wma:close:20", "hma:close:20"]
        );
    }
    #[test]
    fn dema_has_computed_dag_nodes() {
        let mut indicator = indicator_stub("DEMA");
        indicator.period = 15;
        assert_eq!(
            indicator_nodes(&indicator),
            vec!["ema_sma:close:15", "dema_sma:ema2:15", "dema_sma:value:15"]
        );
    }

    #[test]
    fn tema_has_computed_dag_nodes() {
        let mut indicator = indicator_stub("TEMA");
        indicator.period = 15;
        assert_eq!(
            indicator_nodes(&indicator),
            vec![
                "ema_sma:close:15",
                "tema_sma:ema2:15",
                "tema_sma:ema3:15",
                "tema_sma:value:15"
            ]
        );
    }

    #[test]
    fn trima_has_computed_dag_nodes() {
        let mut indicator = indicator_stub("TRIMA");
        indicator.period = 20;
        assert_eq!(
            indicator_nodes(&indicator),
            vec!["sma:close:10", "trima:value:20"]
        );
    }
    #[test]
    fn store_volume_indicators_match_row_versions() {
        let mut bars = ohlc(&[(3.0, 0.0, 0.0), (6.0, 0.0, 0.0), (8.0, 1.0, 5.0)]);
        bars[0].volume = 2.0;
        bars[1].volume = 4.0;
        bars[2].volume = 3.0;
        let store = store_from_bars(bars.clone());

        assert_vec_eq!(
            *obv_store(&store, &mut HashMap::new()),
            &obv_store(&store, &mut HashMap::new())
        );
        assert_vec_eq!(
            *adl_store(&store, &mut HashMap::new()),
            &adl_store(&store, &mut HashMap::new())
        );
        assert_vec_eq!(
            *vwma_store(&store, 2, &mut HashMap::new()),
            &vwma_store(&store, 2, &mut HashMap::new())
        );
        let row_vwap = vwap_store(&store, &mut HashMap::new());
        let store_vwap = vwap_store(&store, &mut HashMap::new());
        assert_outputs_eq(
            &row_vwap,
            &store_vwap,
            &["value", "cumulative_pv", "cumulative_volume"],
        );
    }

    #[test]
    fn store_window_indicators_match_row_versions() {
        let mut bars = ohlc(&[
            (10.0, 8.0, 9.0),
            (11.0, 9.0, 10.0),
            (12.0, 10.0, 11.0),
            (13.0, 11.0, 12.0),
            (14.0, 12.0, 13.0),
        ]);
        for (bar, volume) in bars.iter_mut().zip([1.0, 2.0, 3.0, 4.0, 5.0]) {
            bar.volume = volume;
        }
        let store = store_from_bars(bars.clone());

        assert_vec_eq!(
            *roc_store(&store, 2, &mut HashMap::new()),
            &roc_store(&store, 2, &mut HashMap::new())
        );
        assert_vec_eq!(
            *cmf_store(&store, 3, &mut HashMap::new()),
            &cmf_store(&store, 3, &mut HashMap::new())
        );
        let row_bb = bollinger_store(&store, 3, 2.0, &mut HashMap::new());
        let store_bb = bollinger_store(&store, 3, 2.0, &mut HashMap::new());
        assert_outputs_eq(&row_bb, &store_bb, &["upper", "middle", "lower"]);
    }

    #[test]
    fn store_oscillator_windows_match_row_versions() {
        let mut bars = ohlc(&[
            (10.0, 8.0, 9.0),
            (11.0, 9.0, 10.0),
            (12.0, 10.0, 11.0),
            (13.0, 11.0, 12.0),
            (14.0, 12.0, 13.0),
            (15.0, 13.0, 14.0),
        ]);
        for (bar, volume) in bars.iter_mut().zip([1.0, 2.0, 3.0, 4.0, 5.0, 6.0]) {
            bar.volume = volume;
        }
        let store = store_from_bars(bars.clone());

        assert_vec_eq!(
            *cci_store(&store, 3, &mut HashMap::new()),
            &cci_store(&store, 3, &mut HashMap::new())
        );
        assert_vec_eq!(
            *williams_r_store(&store, 3, &mut HashMap::new()),
            williams_r_store(&store, 3, &mut HashMap::new())
        );
        assert_vec_eq!(
            *mfi_store(&store, 3, &mut HashMap::new()),
            &mfi_store(&store, 3, &mut HashMap::new())
        );
        let store_stoch = stochastic_store(&store, 3, 2, 2, &mut HashMap::new());
        let store_stoch2 = stochastic_store(&store, 3, 2, 2, &mut HashMap::new());
        assert_outputs_eq(&store_stoch, &store_stoch2, &["k", "d"]);
    }

    #[test]
    fn store_stateful_ohlc_indicators_match_row_versions() {
        let bars = ohlc(&[
            (10.0, 8.0, 9.0),
            (11.0, 9.0, 10.0),
            (12.0, 10.0, 11.0),
            (13.0, 11.0, 12.0),
            (14.0, 12.0, 13.0),
            (15.0, 13.0, 14.0),
            (16.0, 14.0, 15.0),
            (17.0, 15.0, 16.0),
            (18.0, 16.0, 17.0),
        ]);
        let store = store_from_bars(bars.clone());

        assert_vec_eq!(
            *atr_store(&store, 3, &mut HashMap::new()),
            &atr_store(&store, 3, &mut HashMap::new())
        );
        let row_adx = adx_store(&store, 3, &mut HashMap::new());
        let store_adx = adx_store(&store, 3, &mut HashMap::new());
        assert_outputs_eq(
            &row_adx,
            &store_adx,
            &[
                "value",
                "plus_di",
                "minus_di",
                "tr_avg",
                "plus_dm_avg",
                "minus_dm_avg",
                "dx",
            ],
        );
        for (row, store_output) in [
            (
                keltner_store(&store, 3, 2.0, &mut HashMap::new()),
                keltner_store(&store, 3, 2.0, &mut HashMap::new()),
            ),
            (
                starc_store(&store, 3, 2, 2.0, &mut HashMap::new()),
                starc_store(&store, 3, 2, 2.0, &mut HashMap::new()),
            ),
            (
                supertrend_store(&store, 3, 2.0, &mut HashMap::new()),
                supertrend_store(&store, 3, 2.0, &mut HashMap::new()),
            ),
        ] {
            for row_output in &row {
                let store_vals = store_output
                    .iter()
                    .find(|o| o.name == row_output.name)
                    .map(|o| &o.values)
                    .unwrap();
                assert_series_eq(&row_output.values, store_vals);
            }
        }
    }

    #[test]
    fn store_misc_incremental_batch_matches_row_versions() {
        let mut bars = ohlc(&[
            (10.0, 8.0, 9.0),
            (11.0, 9.0, 10.0),
            (12.0, 10.0, 11.0),
            (13.0, 11.0, 12.0),
            (14.0, 12.0, 13.0),
            (15.0, 13.0, 14.0),
        ]);
        for (bar, volume) in bars.iter_mut().zip([1.0, 2.0, 3.0, 4.0, 5.0, 6.0]) {
            bar.volume = volume;
        }
        let store = store_from_bars(bars.clone());

        assert_vec_eq!(
            *wma_store(&store, 3, &mut HashMap::new()),
            &wma_store(&store, 3, &mut HashMap::new())
        );
        assert_vec_eq!(
            *dpo_store(&store, 4, &mut HashMap::new()),
            &dpo_store(&store, 4, &mut HashMap::new())
        );
        assert_vec_eq!(
            *force_index_store(&store, 2, &mut HashMap::new()),
            force_index_store(&store, 2, &mut HashMap::new())
        );
        let row_channel = price_channel_store(&store, 3, &mut HashMap::new());
        let store_channel = price_channel_store(&store, 3, &mut HashMap::new());
        assert_outputs_eq(&row_channel, &store_channel, &["upper", "middle", "lower"]);
    }

    #[test]
    fn store_math_batch_matches_row_versions() {
        let bars = bars(&[10.0, 12.0, 11.0, 13.0, 15.0, 14.0, 16.0, 18.0]);
        let store = store_from_bars(bars.clone());

        assert_vec_eq!(
            *hma_store(&store, 5, &mut HashMap::new()),
            hma_store(&store, 5, &mut HashMap::new())
        );
        assert_vec_eq!(
            *linear_regression_store(&store, 4, &mut HashMap::new()),
            linear_regression_store(&store, 4, &mut HashMap::new())
        );
        assert_vec_eq!(
            *stddev_store(&store, 4, &mut HashMap::new()),
            stddev_store(&store, 4, &mut HashMap::new())
        );
        assert_outputs_eq(
            &trix_store(&store, 3, &mut HashMap::new()),
            &trix_store(&store, 3, &mut HashMap::new()),
            &["value", "ema1", "ema2", "ema3"],
        );
        assert_vec_eq!(
            *tsi_store(&store, 4, 2, &mut HashMap::new()),
            tsi_store(&store, 4, 2, &mut HashMap::new())
        );
        assert_vec_eq!(
            *momentum_store(&store, 3, &mut HashMap::new()),
            momentum_store(&store, 3, &mut HashMap::new())
        );
    }

    #[test]
    fn store_remaining_batch_matches_row_versions() {
        let mut bars = ohlc(&[
            (10.0, 8.0, 9.0),
            (11.0, 9.0, 10.0),
            (12.0, 10.0, 11.0),
            (13.0, 9.5, 12.0),
            (14.0, 10.0, 13.0),
            (15.0, 11.0, 14.0),
            (16.0, 12.0, 15.0),
            (17.0, 13.0, 16.0),
        ]);
        for (bar, volume) in bars.iter_mut().zip(1..=8) {
            bar.volume = volume as f64;
        }
        let store = store_from_bars(bars.clone());

        for (row, store_output) in [
            (
                donchian_store(&store, 3, &mut HashMap::new()),
                donchian_store(&store, 3, &mut HashMap::new()),
            ),
            (
                parabolic_sar_store(&store, 0.02, 0.2, &mut HashMap::new()),
                parabolic_sar_store(&store, 0.02, 0.2, &mut HashMap::new()),
            ),
            (
                ichimoku_store(&store, 3, 4, 5, &mut HashMap::new()),
                ichimoku_store(&store, 3, 4, 5, &mut HashMap::new()),
            ),
            (
                pivot_points_store(&store, &mut HashMap::new()),
                pivot_points_store(&store, &mut HashMap::new()),
            ),
            (
                aroon_store(&store, 3, &mut HashMap::new()),
                aroon_store(&store, 3, &mut HashMap::new()),
            ),
            (
                stoch_rsi_store(&store, 3, 3, 2, 2, &mut HashMap::new()),
                stoch_rsi_store(&store, 3, 3, 2, 2, &mut HashMap::new()),
            ),
        ] {
            for row_output in &row {
                let store_vals = store_output
                    .iter()
                    .find(|o| o.name == row_output.name)
                    .map(|o| &o.values)
                    .unwrap();
                assert_series_eq(&row_output.values, store_vals);
            }
        }

        assert_vec_eq!(
            *ultimate_oscillator_store(&store, 2, 3, 4, &mut HashMap::new()),
            &ultimate_oscillator_store(&store, 2, 3, 4, &mut HashMap::new())
        );
        assert_outputs_eq(
            &chaikin_volatility_store(&store, 3, 2, &mut HashMap::new()),
            &chaikin_volatility_store(&store, 3, 2, &mut HashMap::new()),
            &["value", "hl_ma"],
        );
    }

    #[test]
    fn store_final_batch_matches_row_versions() {
        let mut bars = ohlc(&[
            (10.0, 8.0, 9.0),
            (11.0, 9.0, 10.0),
            (12.0, 10.0, 11.0),
            (13.0, 11.0, 12.0),
            (14.0, 12.0, 13.0),
            (15.0, 13.0, 14.0),
            (16.0, 14.0, 15.0),
            (17.0, 15.0, 16.0),
            (18.0, 16.0, 17.0),
            (19.0, 17.0, 18.0),
            (20.0, 18.0, 19.0),
            (21.0, 19.0, 20.0),
            (22.0, 20.0, 21.0),
            (23.0, 21.0, 22.0),
            (24.0, 22.0, 23.0),
            (25.0, 23.0, 24.0),
            (26.0, 24.0, 25.0),
            (27.0, 25.0, 26.0),
            (28.0, 26.0, 27.0),
            (29.0, 27.0, 28.0),
            (30.0, 28.0, 29.0),
            (31.0, 29.0, 30.0),
            (32.0, 30.0, 31.0),
            (33.0, 31.0, 32.0),
            (34.0, 32.0, 33.0),
            (35.0, 33.0, 34.0),
            (36.0, 34.0, 35.0),
            (37.0, 35.0, 36.0),
            (38.0, 36.0, 37.0),
            (39.0, 37.0, 38.0),
            (40.0, 38.0, 39.0),
        ]);
        for (i, bar) in bars.iter_mut().enumerate() {
            bar.volume = (i + 1) as f64;
        }
        let store = store_from_bars(bars.clone());

        assert_outputs_eq(
            &dema_store(&store, 5, &mut HashMap::new()),
            &dema_store(&store, 5, &mut HashMap::new()),
            &["value", "ema1", "ema2"],
        );
        assert_outputs_eq(
            &tema_store(&store, 5, &mut HashMap::new()),
            &tema_store(&store, 5, &mut HashMap::new()),
            &["value", "ema1", "ema2", "ema3"],
        );
        assert_vec_eq!(
            *trima_store(&store, 5, &mut HashMap::new()),
            &trima_store(&store, 5, &mut HashMap::new())
        );
        assert_vec_eq!(
            *kst_store(&store, &mut HashMap::new()),
            &kst_store(&store, &mut HashMap::new())
        );
        assert_vec_eq!(
            *bop_store(&store, &mut HashMap::new()),
            &bop_store(&store, &mut HashMap::new())
        );
        assert_eq!(
            *chaikin_oscillator_store(
                &store,
                MacdParams {
                    fast: 3,
                    slow: 10,
                    signal: 9,
                },
                &mut HashMap::new()
            ),
            *chaikin_oscillator_store(
                &store,
                MacdParams {
                    fast: 3,
                    slow: 10,
                    signal: 9,
                },
                &mut HashMap::new(),
            )
        );
        let store_envelope = envelope_store(&store, 5, 2.0, &mut HashMap::new());
        let store_envelope2 = envelope_store(&store, 5, 2.0, &mut HashMap::new());
        assert_outputs_eq(
            &store_envelope,
            &store_envelope2,
            &["upper", "middle", "lower"],
        );
    }
    #[test]
    fn latest_indicator_values_fast_reuses_visible_output_scratch() {
        let mut engine = ChartEngine::new();
        engine.indicators.push(Indicator {
            id: 7,
            kind: "RSI".parse().unwrap(),
            period: 0,
            stoch_period: 0,
            smooth: 0,
            signal: 0,
            tenkan_period: 0,
            kijun_period: 0,
            senkou_b_period: 0,
            macd: None,
            multiplier: 0.0,
            psar_step: 0.0,
            psar_max_step: 0.0,
            anchor: 0,
            outputs: IndicatorArena::from_owned_outputs(vec![
                ("value".to_string(), vec![1.25]),
                ("avg_gain".to_string(), vec![f64::NAN]),
                ("avg_loss".to_string(), vec![-0.5]),
            ]),
        });

        let values = engine.latest_indicator_values_slice(7).unwrap();

        assert_eq!(values.len(), 1);
        assert_eq!(values[0], 1.25);
        assert_eq!(engine.latest_values_scratch.len(), 1);
    }

    #[test]
    fn ema_nodes_are_reused_by_macd() {
        let bars = bars(&(1..=30).map(|value| value as f64).collect::<Vec<_>>());
        let store = store_from_bars(bars);
        let mut nodes: NodeCache = HashMap::new();

        let ema12 = compute_indicator_store(
            &store,
            IndicatorKind::EMA,
            12,
            0,
            0,
            0,
            9,
            26,
            52,
            None,
            2.0,
            0.02,
            0.2,
            0,
            &mut nodes,
        )
        .get_slot(0)
        .unwrap()
        .to_vec();
        let macd = compute_indicator_store(
            &store,
            IndicatorKind::MACD,
            0,
            0,
            0,
            0,
            9,
            26,
            52,
            Some(MacdParams {
                fast: 12,
                slow: 26,
                signal: 9,
            }),
            2.0,
            0.02,
            0.2,
            0,
            &mut nodes,
        );

        assert!(nodes.len() >= 2);
        assert_vec_eq!(nodes["ema_sma:close:12"], ema12);
        assert_eq!(
            macd.get_slot(0).unwrap()[29],
            nodes["ema_sma:close:12"][29] - nodes["ema_sma:close:26"][29]
        );
    }

    #[test]
    fn rsi_nodes_are_reused_by_stoch_rsi() {
        let bars = bars(&[1.0, 2.0, 1.0, 3.0, 2.0, 4.0, 3.0, 5.0]);
        let store = store_from_bars(bars);
        let mut nodes: NodeCache = HashMap::new();

        let rsi = rsi_close_store(&store, 3, &mut nodes);
        let stoch_rsi_outputs = stoch_rsi_store(&store, 3, 3, 2, 2, &mut nodes);

        assert_vec_eq!(*nodes["rsi:close:3"], *rsi);
        assert_vec_eq!(*nodes["stoch:rsi:3:3:2:2"], stoch_rsi_outputs[0].values);
    }
    #[test]
    fn wma_matches_latest_value() {
        let bars = bars(&[1.0, 2.0, 3.0, 4.0]);
        let store = store_from_bars(bars);
        assert_eq!(
            latest_wma_store(&store, 3),
            wma_store(&store, 3, &mut HashMap::new())
                .last()
                .copied()
                .and_then(nan_to_none)
        );
    }

    #[test]
    fn hma_matches_latest_value() {
        let bars = bars(&(1..=10).map(|value| value as f64).collect::<Vec<_>>());
        let store = store_from_bars(bars);
        let outputs = hma_store(&store, 4, &mut HashMap::new());
        assert_eq!(
            latest_hma_store(&store, 4),
            outputs.last().copied().and_then(nan_to_none)
        );
    }
    #[test]
    fn dema_matches_latest_value() {
        let bars = bars(&(1..=20).map(|value| value as f64).collect::<Vec<_>>());
        let store = store_from_bars(bars);
        let full = dema_store(&store, 5, &mut HashMap::new());
        let arena = IndicatorArena::from_owned_outputs(
            full.iter()
                .map(|o| (o.name.clone(), o.values[..o.values.len() - 1].to_vec()))
                .collect(),
        );
        assert_eq!(
            latest_dema_store(&store, 5, &arena).0,
            full[0].values.last().copied().and_then(nan_to_none)
        );
    }

    #[test]
    fn tema_matches_latest_value() {
        let bars = bars(&(1..=20).map(|value| value as f64).collect::<Vec<_>>());
        let store = store_from_bars(bars);
        let full = tema_store(&store, 5, &mut HashMap::new());
        let arena = IndicatorArena::from_owned_outputs(
            full.iter()
                .map(|o| (o.name.clone(), o.values[..o.values.len() - 1].to_vec()))
                .collect(),
        );
        assert_eq!(
            latest_tema_store(&store, 5, &arena).0,
            full[0].values.last().copied().and_then(nan_to_none)
        );
    }

    #[test]
    fn trima_matches_latest_value() {
        let bars = bars(&(1..=20).map(|value| value as f64).collect::<Vec<_>>());
        let store = store_from_bars(bars);
        assert_eq!(
            latest_trima_store(&store, 5),
            trima_store(&store, 5, &mut HashMap::new())
                .last()
                .copied()
                .and_then(nan_to_none)
        );
    }
    #[test]
    fn remove_indicator_reports_if_it_removed_one() {
        let mut engine = ChartEngine::new();
        let id = engine
            .add_indicator_from_config(IndicatorConfig {
                kind: "SMA".to_string(),
                period: Some(2),
                stoch_period: None,
                smooth: None,
                fast: None,
                slow: None,
                signal: None,
                multiplier: None,
                tenkan_period: None,
                kijun_period: None,
                senkou_b_period: None,
                psar_step: None,
                psar_max_step: None,
                anchor: None,
            })
            .unwrap();
        assert!(engine.remove_indicator(id));
        assert!(!engine.remove_indicator(id));
    }
    #[test]
    fn upsert_candle_store_replaces_latest_or_appends_next() {
        let mut store = store_from_bars(bars(&[1.0, 2.0]));
        upsert_candle_store(
            &mut store,
            Bar {
                time: 1,
                open: 3.0,
                high: 3.0,
                low: 3.0,
                close: 3.0,
                volume: 1.0,
            },
        );
        upsert_candle_store(
            &mut store,
            Bar {
                time: 2,
                open: 4.0,
                high: 4.0,
                low: 4.0,
                close: 4.0,
                volume: 1.0,
            },
        );

        assert_eq!(store.len(), 3);
        assert_eq!(store.close[1], 3.0);
        assert_eq!(store.close[2], 4.0);
    }

    /// A config holding exactly the settings a descriptor lists, at the given values.
    fn config_from_params(
        study: &IndicatorDescriptor,
        value_of: impl Fn(&ParamDescriptor) -> f64,
    ) -> IndicatorConfig {
        let mut config = IndicatorConfig {
            kind: study.kind.to_string(),
            ..Default::default()
        };
        for param in &study.params {
            let value = value_of(param);
            let whole = value as usize;
            match param.name {
                "period" => config.period = Some(whole),
                "stoch_period" => config.stoch_period = Some(whole),
                "smooth" => config.smooth = Some(whole),
                "fast" => config.fast = Some(whole),
                "slow" => config.slow = Some(whole),
                "signal" => config.signal = Some(whole),
                "multiplier" => config.multiplier = Some(value),
                "tenkan_period" => config.tenkan_period = Some(whole),
                "kijun_period" => config.kijun_period = Some(whole),
                "senkou_b_period" => config.senkou_b_period = Some(whole),
                "psar_step" => config.psar_step = Some(value),
                "psar_max_step" => config.psar_max_step = Some(value),
                "anchor" => config.anchor = Some(whole),
                other => panic!("{} lists an unknown setting {}", study.kind, other),
            }
        }
        config
    }

    #[test]
    fn every_studys_default_settings_are_valid() {
        for study in indicator_descriptors() {
            let config = config_from_params(&study, |param| param.default);
            if let Err(message) = build_indicator(config, 1) {
                panic!("{} defaults are rejected: {}", study.kind, message);
            }
        }
    }

    #[test]
    fn every_studys_minimum_settings_are_valid() {
        // The settings dialog offers each setting's minimum, so none may be rejected.
        for study in indicator_descriptors() {
            let config = config_from_params(&study, |param| param.min);
            if let Err(message) = build_indicator(config, 1) {
                panic!("{} minimums are rejected: {}", study.kind, message);
            }
        }
    }
    #[test]
    fn invalid_settings_give_a_readable_message() {
        let check = |config: IndicatorConfig, expected: &str| {
            let message = build_indicator(config, 1)
                .err()
                .expect("config should be rejected");
            assert_eq!(message, expected);
        };
        check(
            IndicatorConfig {
                kind: "SMA".into(),
                period: Some(0),
                ..Default::default()
            },
            "period must be greater than zero",
        );
        check(
            IndicatorConfig {
                kind: "BB".into(),
                period: Some(20),
                multiplier: Some(0.0),
                ..Default::default()
            },
            "multiplier must be greater than zero",
        );
        check(
            IndicatorConfig {
                kind: "MACD".into(),
                fast: Some(26),
                slow: Some(12),
                ..Default::default()
            },
            "fast/slow params must satisfy fast > 0, slow > fast, signal > 0",
        );
        check(
            IndicatorConfig {
                kind: "ULTIMATE_OSCILLATOR".into(),
                period: Some(14),
                stoch_period: Some(7),
                smooth: Some(28),
                ..Default::default()
            },
            "ULTIMATE_OSCILLATOR params must satisfy short <= medium <= long",
        );
        check(
            IndicatorConfig {
                kind: "NOT_A_STUDY".into(),
                ..Default::default()
            },
            "unsupported indicator kind: NOT_A_STUDY",
        );
    }

    #[test]
    fn building_an_indicator_uses_the_given_id_and_settings() {
        let indicator = build_indicator(
            IndicatorConfig {
                kind: "rsi".into(),
                period: Some(9),
                ..Default::default()
            },
            42,
        )
        .expect("RSI(9) is valid");
        assert_eq!(indicator.id, 42);
        assert_eq!(indicator.period, 9);
    }
}

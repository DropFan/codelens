//! `codelens estimate` — development cost estimation with pluggable models
//! (COCOMO I/II, Putnam, LOCOMO).

use anyhow::{bail, Context, Result};

use codelens_core::analyze;
use codelens_core::output::Report;

use super::{load_partial_config, resolve_config, write_report};
use crate::cli;

pub(crate) fn run_estimate(args: &cli::EstimateArgs, advanced: &cli::AdvancedArgs) -> Result<()> {
    let partial = load_partial_config(advanced)?;
    let output = args.output.to_output_args();
    let config = resolve_config(&args.filter, &output, advanced, partial.as_ref());
    if config.output.format == codelens_core::config::OutputFormatType::Sarif {
        bail!("SARIF output is not supported by the estimate command");
    }
    if matches!(args.model, cli::ModelArg::All)
        && (config.output.summary_only || config.output.top_n.is_some())
    {
        bail!("--summary and --top require a single estimate --model");
    }
    let result = analyze(&args.paths, &config).context("Analysis failed")?;

    let cost_config = codelens_core::CostConfig {
        average_wage: args.avg_wage,
        overhead: args.overhead,
    };

    if matches!(args.model, cli::ModelArg::All) {
        return run_estimate_all(&result.summary, args, &cost_config, &config.output);
    }

    let model: Box<dyn codelens_core::EstimationModel> = build_model(args);

    let report =
        codelens_core::insight::estimation::estimate(&result.summary, model.as_ref(), &cost_config);
    write_report(Report::Estimation(report), &config.output)
}

fn build_model(args: &cli::EstimateArgs) -> Box<dyn codelens_core::EstimationModel> {
    match args.model {
        cli::ModelArg::CocomoBasic | cli::ModelArg::All => Box::new(build_cocomo_basic(args)),
        cli::ModelArg::Cocomo2 => Box::new(build_cocomo2(args)),
        cli::ModelArg::Putnam => Box::new(build_putnam(args)),
        cli::ModelArg::Locomo => Box::new(build_locomo_model(args)),
    }
}

fn build_cocomo_basic(args: &cli::EstimateArgs) -> codelens_core::CocomoBasicModel {
    let mut model = codelens_core::CocomoBasicModel::default();
    if let Some(project_type) = args.project_type {
        model.project_type = project_type.into();
    }
    if let Some(eaf) = args.eaf {
        model.eaf = eaf;
    }
    model
}

fn build_cocomo2(args: &cli::EstimateArgs) -> codelens_core::CocomoIIModel {
    let mut model = codelens_core::CocomoIIModel::default();
    if let Some(sf) = args.sf_sum {
        model.scale_factors = [sf / 5.0; 5];
    }
    if let Some(eaf) = args.eaf {
        model.eaf = eaf;
    }
    model
}

fn build_putnam(args: &cli::EstimateArgs) -> codelens_core::PutnamModel {
    let mut model = codelens_core::PutnamModel::default();
    if let Some(ck) = args.ck {
        model.ck = ck;
    }
    if let Some(d0) = args.d0 {
        model.d0 = d0;
    }
    model
}

/// Resolve LOCOMO pricing: preset base values (matching scc), overridden
/// by any explicitly passed --llm-* flag.
fn build_locomo_model(args: &cli::EstimateArgs) -> codelens_core::LocomoModel {
    let (base_in, base_out, base_tps) = match args.locomo_preset.unwrap_or_default() {
        cli::LocomoPresetArg::Large => (10.0, 30.0, 30.0),
        cli::LocomoPresetArg::Medium => (3.0, 15.0, 50.0),
        cli::LocomoPresetArg::Small => (0.5, 2.0, 100.0),
        cli::LocomoPresetArg::Local => (0.0, 0.0, 15.0),
    };
    codelens_core::LocomoModel {
        input_price_per_m: args.llm_input_price.unwrap_or(base_in),
        output_price_per_m: args.llm_output_price.unwrap_or(base_out),
        tokens_per_second: args.llm_tps.unwrap_or(base_tps),
        ..Default::default()
    }
}

fn run_estimate_all(
    summary: &codelens_core::Summary,
    args: &cli::EstimateArgs,
    cost_config: &codelens_core::CostConfig,
    output: &codelens_core::config::OutputConfig,
) -> Result<()> {
    let cocomo_basic = build_cocomo_basic(args);
    let cocomo2 = build_cocomo2(args);
    let putnam = build_putnam(args);
    let locomo = build_locomo_model(args);

    let models: Vec<&dyn codelens_core::EstimationModel> =
        vec![&cocomo_basic, &cocomo2, &putnam, &locomo];
    let comparison =
        codelens_core::insight::estimation::estimate_all(summary, &models, cost_config);
    write_report(Report::EstimationComparison(comparison), output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;
    use std::io::Write;

    fn parsed_estimate_args() -> cli::EstimateArgs {
        let parsed = crate::cli::Cli::try_parse_from(["codelens", "estimate", "."]).unwrap();
        let crate::cli::Command::Estimate(args) = parsed.command.unwrap() else {
            panic!("expected estimate command");
        };
        args
    }

    #[test]
    fn omitted_model_parameters_keep_the_estimator_defaults() {
        let args = parsed_estimate_args();

        let basic = build_cocomo_basic(&args);
        let basic_default = codelens_core::CocomoBasicModel::default();
        assert_eq!(basic.project_type, basic_default.project_type);
        assert_eq!(basic.eaf, basic_default.eaf);

        let putnam = build_putnam(&args);
        let putnam_default = codelens_core::PutnamModel::default();
        assert_eq!(putnam.ck, putnam_default.ck);
        assert_eq!(putnam.d0, putnam_default.d0);

        let locomo = build_locomo_model(&args);
        let locomo_default = codelens_core::LocomoModel::default();
        assert_eq!(locomo.input_price_per_m, locomo_default.input_price_per_m);
        assert_eq!(locomo.output_price_per_m, locomo_default.output_price_per_m);
        assert_eq!(locomo.tokens_per_second, locomo_default.tokens_per_second);
    }

    #[test]
    fn config_sarif_is_rejected_before_estimation() {
        let mut config_file = tempfile::NamedTempFile::new().unwrap();
        writeln!(config_file, "output = \"sarif\"").unwrap();
        let cli = crate::cli::Cli::try_parse_from([
            "codelens",
            "estimate",
            ".",
            "--config",
            config_file.path().to_str().unwrap(),
        ])
        .unwrap();
        let crate::cli::Command::Estimate(args) = cli.command.as_ref().unwrap() else {
            panic!("expected estimate command");
        };

        let error = run_estimate(args, &cli.advanced).unwrap_err().to_string();
        assert!(error.contains("SARIF output is not supported"));
    }
}

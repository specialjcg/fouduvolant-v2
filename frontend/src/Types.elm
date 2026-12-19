module Types exposing (..)

import ApiError exposing (ApiError)
import Dict exposing (Dict)
import Time


type alias Flags =
    { apiBase : String, open : String, showPast : Bool, public : Bool }


type alias Model =
    { api : String
    , tournaments : List Summary
    , sel : Maybe Sel
    , newName : String
    , listSearch : String
    , err : Maybe String
    , wantStep : Maybe Step
    , showPast : Bool
    , now : Time.Posix
    , zone : Time.Zone
    , public : Bool
    , danger : Maybe Danger
    , flash : Maybe Flash
    }


{-| A short confirmation shown after an action, hidden after a few seconds. -}
type alias Flash =
    { id : Int
    , text : String
    }


{-| An irreversible action held until the organiser confirms it. -}
type Danger
    = DeleteTournamentDanger Summary
    | ResetTournamentDanger
    | ResetBracketDanger
    | ResetMatchDanger String
    | CloseCourtDanger String Int


{-| State of the currently selected tournament. -}
type alias Sel =
    { id : String
    , view : TView
    , board : Board
    , newTeamName : String
    , newTeam : String
    , newTeam2 : String
    , newTeamPool : String
    , importText : String
    , courts : String
    , teamA : String
    , teamB : String
    , scores : Dict String ( String, String )
    , standings : List PoolStandings
    , schedule : List ForecastCourt
    , bracket : List BracketNode
    , perPool : String
    , totalQualified : String
    , step : Step
    , numPools : String
    , editing : Maybe String
    , dragged : Maybe String
    , confirmForfeit : Maybe String
    , confirmation : Maybe PendingConfirmation
    , forfeitOpen : Maybe String
    , scheduleSearch : String
    , scheduleHideDone : Bool
    , teamEdit : Maybe TeamEditDraft
    , rests : Dict String Int
    }


{-| Which score endpoint a submission targets: live entry or correction. -}
type ScoreAction
    = LiveScore
    | ScoreCorrection


{-| A score sent to the server, live or as a correction. -}
type alias ScoreSubmission =
    { action : ScoreAction
    , matchId : String
    , a : Int
    , b : Int
    }


{-| Qualification settings sent with a bracket draw. -}
type alias DrawRequest =
    { perPool : Int
    , totalQualified : Maybe Int
    }


{-| A request the server held back until the operator confirms it. -}
type HeldRequest
    = HeldScore ScoreSubmission
    | HeldDraw DrawRequest


{-| A held request and the server's reason for asking. -}
type alias PendingConfirmation =
    { request : HeldRequest
    , reason : String
    }


{-| In-progress edit of a team's name/players (inline form in the team list). -}
type alias TeamEditDraft =
    { id : String
    , name : String
    , player1 : String
    , player2 : String
    }


type Step
    = StepTeams
    | StepPools
    | StepBoard
    | StepSchedule
    | StepFinals
    | StepRanking


type alias BracketNode =
    { kind : String
    , round : Int
    , index : Int
    , teamA : Maybe String
    , teamB : Maybe String
    , winner : Maybe String
    , feeds : Maybe Int
    , matchId : Maybe String
    , pointsA : Int
    , pointsB : Int
    , sets : List ( Int, Int )
    , irregular : Bool
    }


type alias PoolStandings =
    { poolId : String, name : String, rows : List StandingRow }


type alias StandingRow =
    { name : String, rank : Int, played : Int, wins : Int, pf : Int, pa : Int, diff : Int }


type alias Summary =
    { id : String, name : String, phase : String, createdAt : Int }


type alias Team =
    { id : String, name : String, player1 : String, player2 : String, forfeited : Bool }


type alias TView =
    { id : String
    , name : String
    , phase : String
    , teams : List Team
    , pools : List PoolV
    , courts : List String
    , closingCourts : List String
    , scoringRule : ScoringRule
    , poolCourts : List PoolCourt
    , bracketFormat : String
    , roundFormats : Dict String String
    }


{-| How strictly entered scores must follow the BWF rules. -}
type ScoringRule
    = Bwf
    | Free


type alias PoolV =
    { id : String, name : String, teams : List String }


type alias PoolCourt =
    { pool : String, court : String }


type alias Board =
    { courts : List CourtPlan, matches : List MatchV }


type alias ForecastCourt =
    { court : String, matches : List ForecastMatch }


type alias ForecastMatch =
    { id : String
    , teamA : String
    , teamB : String
    , pool : Maybe String
    , status : String
    , pointsA : Int
    , pointsB : Int
    , etaMin : Int
    }


{-| What an automatic dispatch did: matches started, ready matches held for rest. -}
type alias DispatchResult =
    { started : List String
    , resting : Int
    }


type alias CourtPlan =
    { court : String, current : Maybe String, next : Maybe Sugg, previews : List Sugg }


type alias Sugg =
    { matchId : String, needsRest : Bool }


type alias MatchV =
    { id : String
    , teamA : String
    , teamB : String
    , status : String
    , court : Maybe String
    , doneOrder : Maybe Int
    , pointsA : Int
    , pointsB : Int
    , pool : Maybe String
    , sets : List ( Int, Int )
    , conceded : Bool
    , irregular : Bool
    , startedAt : Maybe Int
    }


type Msg
    = GotTournaments (Result ApiError (List Summary))
    | SetNewName String
    | SetListSearch String
    | CreateTournament
    | Created (Result ApiError String)
    | OpenT String
    | DeleteTournament String
    | AskDanger Danger
    | ConfirmDanger
    | CancelDanger
    | HideFlash Int
    | DismissError
    | Deleted (Result ApiError ())
    | CloseT
    | GotView (Result ApiError TView)
    | GotBoard (Result ApiError Board)
    | GotStandings (Result ApiError (List PoolStandings))
    | GotSchedule (Result ApiError (List ForecastCourt))
    | GotBracket (Result ApiError (List BracketNode))
    | SetPerPool String
    | SetTotalQualified String
    | GenBracket
    | AdvanceBracket
    | ResetBracket
    | SetFinalsFormat String
    | SetRoundFormat Int String
    | FinalsFormatSaved (Result ApiError ())
    | BracketResetForRegen (Result ApiError ())
    | SetNewTeamName String
    | SetNewTeam String
    | SetNewTeam2 String
    | SetNewTeamPool String
    | AddTeam
    | SetImportText String
    | ImportList
    | DeleteTeam String
    | AskForfeit String
    | CancelForfeit
    | ConfirmForfeit String
    | GoStep Step
    | SetNumPools String
    | AutoPools
    | ProposeIdealPools
    | ShufflePools
    | ShufflePoolsSeeded Time.Posix
    | PrintPools
    | StartRest String
    | RestStartedAt String Time.Posix
    | EndRest String
    | StartPools
    | ResetTournament
    | RedoPools
    | DragStart String
    | DropOn String
    | NoOp
    | SetCourts String
    | SaveCourts
    | AddCourt
    | GenPoolMatches String
    | AssignPoolCourt String String
    | SetTeamA String
    | SetTeamB String
    | ScheduleMatch
    | Dispatch
    | Dispatched (Result ApiError DispatchResult)
    | StartMatch String String
    | SetScore String Int String
    | SubmitScore String
    | EditScore String Int Int
    | CancelEdit
    | Rescore String
    | ResetMatch String
    | ConcedeMatch String String
    | ToggleForfeit String
    | UnstartMatch String
    | CloseCourt String
    | CloseCourtAfterMatch String
    | KeepCourt String
    | SetScoringRule ScoringRule
    | PostponeMatch String
    | MoveMatch String String
    | SetScheduleSearch String
    | ToggleScheduleHideDone
    | StartTeamEdit Team
    | SetTeamEdit TeamEditDraft
    | CancelTeamEdit
    | SaveTeamEdit
    | ScoreSent ScoreSubmission (Result ApiError ())
    | DrawSent DrawRequest (Result ApiError ())
    | ConfirmHeld
    | CancelHeld
    | Mutated (Result ApiError ())
    | Tick Time.Posix
    | GotZone Time.Zone
    | ToggleShowPast

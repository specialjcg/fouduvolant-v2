module Api exposing (..)

import ApiError
import Http
import Json.Decode as D
import Json.Encode as E
import Decoders exposing (..)
import Types exposing (..)


loadTournaments : String -> Cmd Msg
loadTournaments api =
    Http.get { url = api ++ "/tournaments", expect = ApiError.expectJson GotTournaments (D.list summaryDec) }


deleteTournament : String -> String -> Cmd Msg
deleteTournament api id =
    Http.request
        { method = "DELETE"
        , headers = []
        , url = api ++ "/tournaments/" ++ id
        , body = Http.emptyBody
        , expect = ApiError.expectNothing Deleted
        , timeout = Nothing
        , tracker = Nothing
        }


loadView : String -> String -> Cmd Msg
loadView api id =
    Http.get { url = api ++ "/tournaments/" ++ id, expect = ApiError.expectJson GotView tviewDec }


loadBoard : String -> String -> Cmd Msg
loadBoard api id =
    Http.get { url = api ++ "/tournaments/" ++ id ++ "/board", expect = ApiError.expectJson GotBoard boardDec }


loadStandings : String -> String -> Cmd Msg
loadStandings api id =
    Http.get
        { url = api ++ "/tournaments/" ++ id ++ "/standings"
        , expect = ApiError.expectJson GotStandings (D.list poolStandingsDec)
        }


loadSchedule : String -> String -> Cmd Msg
loadSchedule api id =
    Http.get
        { url = api ++ "/tournaments/" ++ id ++ "/schedule"
        , expect = ApiError.expectJson GotSchedule (D.list forecastCourtDec)
        }


createTournament : String -> String -> Cmd Msg
createTournament api name =
    Http.post
        { url = api ++ "/tournaments"
        , body =
            Http.jsonBody
                (E.object
                    [ ( "name", E.string name )
                    , ( "pool_format", E.string "BestOf1" )
                    , ( "bracket_format", E.string "BestOf1" )
                    ]
                )
        , expect = ApiError.expectJson Created (D.field "id" D.string)
        }


addTeam : String -> String -> String -> String -> String -> Cmd Msg
addTeam api tid name player1 player2 =
    postEmpty api
        ("/tournaments/" ++ tid ++ "/teams")
        (E.object
            [ ( "name", E.string name )
            , ( "player1", E.string player1 )
            , ( "player2", E.string player2 )
            ]
        )


addLateTeam : String -> String -> { name : String, player1 : String, player2 : String, pool : String } -> Cmd Msg
addLateTeam api tid team =
    postEmpty api
        ("/tournaments/" ++ tid ++ "/teams/late")
        (E.object
            [ ( "name", E.string team.name )
            , ( "player1", E.string team.player1 )
            , ( "player2", E.string team.player2 )
            , ( "pool_id", E.string team.pool )
            ]
        )


importTeams : String -> String -> List String -> Cmd Msg
importTeams api tid lines =
    postEmpty api
        ("/tournaments/" ++ tid ++ "/teams/import")
        (E.object [ ( "lines", E.list E.string lines ) ])


configureCourts : String -> String -> Int -> Cmd Msg
configureCourts api tid n =
    postEmpty api ("/tournaments/" ++ tid ++ "/courts") (E.object [ ( "count", E.int n ) ])


addCourt : String -> String -> Cmd Msg
addCourt api tid =
    postEmpty api ("/tournaments/" ++ tid ++ "/courts/add") (E.object [])


closeCourt : String -> String -> String -> Cmd Msg
closeCourt api tid courtId =
    postEmpty api ("/tournaments/" ++ tid ++ "/courts/" ++ courtId ++ "/close") (E.object [])


closeCourtAfterMatch : String -> String -> String -> Cmd Msg
closeCourtAfterMatch api tid courtId =
    postEmpty api ("/tournaments/" ++ tid ++ "/courts/" ++ courtId ++ "/close-after-match") (E.object [])


keepCourt : String -> String -> String -> Cmd Msg
keepCourt api tid courtId =
    postEmpty api ("/tournaments/" ++ tid ++ "/courts/" ++ courtId ++ "/keep") (E.object [])


setScoringRule : String -> String -> ScoringRule -> Cmd Msg
setScoringRule api tid rule =
    postEmpty api ("/tournaments/" ++ tid ++ "/scoring-rule") (E.object [ ( "rule", E.string (scoringRuleName rule) ) ])


scoringRuleName : ScoringRule -> String
scoringRuleName rule =
    case rule of
        Bwf ->
            "Bwf"

        Free ->
            "Free"


loadBracket : String -> String -> Cmd Msg
loadBracket api id =
    Http.get
        { url = api ++ "/tournaments/" ++ id ++ "/bracket"
        , expect = ApiError.expectJson GotBracket (D.list bracketNodeDec)
        }


{-| Draw the bracket; the server may hold it back while pool matches remain (HTTP 409). -}
genBracket : String -> String -> DrawRequest -> Cmd Msg
genBracket api tid draw =
    Http.post
        { url = api ++ "/tournaments/" ++ tid ++ "/bracket"
        , body = Http.jsonBody (drawBody draw False)
        , expect = ApiError.expectNothing (DrawSent draw)
        }


{-| Re-send a draw the operator confirmed. -}
sendConfirmedDraw : String -> String -> DrawRequest -> Cmd Msg
sendConfirmedDraw api tid draw =
    postEmpty api ("/tournaments/" ++ tid ++ "/bracket") (drawBody draw True)


drawBody : DrawRequest -> Bool -> E.Value
drawBody draw confirmed =
    E.object
        (( "per_pool", E.int draw.perPool )
            :: ( "force", E.bool confirmed )
            :: (case draw.totalQualified of
                    Just total ->
                        [ ( "total_qualified", E.int total ) ]

                    Nothing ->
                        []
               )
        )


advBracket : String -> String -> Cmd Msg
advBracket api tid =
    Http.post
        { url = api ++ "/tournaments/" ++ tid ++ "/bracket/advance"
        , body = Http.emptyBody
        , expect = ApiError.expectNothing Mutated
        }


resetBracket : String -> String -> Cmd Msg
resetBracket api tid =
    Http.post
        { url = api ++ "/tournaments/" ++ tid ++ "/bracket/reset"
        , body = Http.emptyBody
        , expect = ApiError.expectNothing Mutated
        }


setBracketFormat : String -> String -> String -> Cmd Msg
setBracketFormat api tid fmt =
    Http.post
        { url = api ++ "/tournaments/" ++ tid ++ "/bracket-format"
        , body = Http.jsonBody (E.object [ ( "format", E.string fmt ) ])
        , expect = ApiError.expectNothing FinalsFormatSaved
        }


setBracketRoundFormat : String -> String -> Int -> String -> Cmd Msg
setBracketRoundFormat api tid size fmt =
    Http.post
        { url = api ++ "/tournaments/" ++ tid ++ "/bracket-round-format"
        , body = Http.jsonBody (E.object [ ( "round_size", E.int size ), ( "format", E.string fmt ) ])
        , expect = ApiError.expectNothing FinalsFormatSaved
        }


resetForRegen : String -> String -> Cmd Msg
resetForRegen api tid =
    Http.post
        { url = api ++ "/tournaments/" ++ tid ++ "/bracket/reset"
        , body = Http.emptyBody
        , expect = ApiError.expectNothing BracketResetForRegen
        }


forfeitTeam : String -> String -> String -> Cmd Msg
forfeitTeam api tid teamId =
    postEmpty api ("/tournaments/" ++ tid ++ "/teams/" ++ teamId ++ "/forfeit") (E.object [])


editTeam : String -> String -> String -> String -> String -> String -> Cmd Msg
editTeam api tid teamId name player1 player2 =
    Http.request
        { method = "PUT"
        , headers = []
        , url = api ++ "/tournaments/" ++ tid ++ "/teams/" ++ teamId
        , body =
            Http.jsonBody
                (E.object
                    [ ( "name", E.string name )
                    , ( "player1", E.string player1 )
                    , ( "player2", E.string player2 )
                    ]
                )
        , expect = ApiError.expectNothing Mutated
        , timeout = Nothing
        , tracker = Nothing
        }


deleteTeam : String -> String -> String -> Cmd Msg
deleteTeam api tid teamId =
    Http.request
        { method = "DELETE"
        , headers = []
        , url = api ++ "/tournaments/" ++ tid ++ "/teams/" ++ teamId
        , body = Http.emptyBody
        , expect = ApiError.expectNothing Mutated
        , timeout = Nothing
        , tracker = Nothing
        }



postPools : String -> String -> List ( String, List String ) -> Cmd Msg
postPools api tid pools =
    postEmpty api
        ("/tournaments/" ++ tid ++ "/pools")
        (E.object
            [ ( "pools"
              , E.list
                    (\( name, teams ) ->
                        E.object
                            [ ( "name", E.string name )
                            , ( "teams", E.list E.string teams )
                            ]
                    )
                    pools
              )
            ]
        )


genPoolMatches : String -> String -> String -> Cmd Msg
genPoolMatches api tid poolId =
    Http.post
        { url = api ++ "/tournaments/" ++ tid ++ "/pools/" ++ poolId ++ "/matches"
        , body = Http.emptyBody
        , expect = ApiError.expectNothing Mutated
        }


assignPoolCourt : String -> String -> String -> String -> Cmd Msg
assignPoolCourt api tid poolId courtId =
    postEmpty api
        ("/tournaments/" ++ tid ++ "/pools/" ++ poolId ++ "/court")
        (E.object [ ( "court_id", E.string courtId ) ])


scheduleMatch : String -> String -> String -> String -> Cmd Msg
scheduleMatch api tid a b =
    postEmpty api
        ("/tournaments/" ++ tid ++ "/matches")
        (E.object
            [ ( "format", E.string "BestOf1" )
            , ( "team_a", E.string a )
            , ( "team_b", E.string b )
            ]
        )


startMatch : String -> String -> String -> Cmd Msg
startMatch api matchId courtId =
    postEmpty api ("/matches/" ++ matchId ++ "/start") (E.object [ ( "court_id", E.string courtId ) ])


{-| Send a score; the server may hold it back until confirmed (HTTP 409). -}
sendScore : String -> ScoreSubmission -> Cmd Msg
sendScore api submission =
    Http.post
        { url = api ++ scorePath submission
        , body = Http.jsonBody (scoreBody submission False)
        , expect = ApiError.expectNothing (ScoreSent submission)
        }


{-| Re-send a score the operator confirmed. -}
sendConfirmedScore : String -> ScoreSubmission -> Cmd Msg
sendConfirmedScore api submission =
    Http.post
        { url = api ++ scorePath submission
        , body = Http.jsonBody (scoreBody submission True)
        , expect = ApiError.expectNothing (ScoreSent submission)
        }


scorePath : ScoreSubmission -> String
scorePath submission =
    case submission.action of
        LiveScore ->
            "/matches/" ++ submission.matchId ++ "/sets"

        ScoreCorrection ->
            "/matches/" ++ submission.matchId ++ "/rescore"


scoreBody : ScoreSubmission -> Bool -> E.Value
scoreBody submission confirmed =
    let
        confirmationField =
            case submission.action of
                LiveScore ->
                    "force"

                ScoreCorrection ->
                    "cascade"
    in
    E.object
        [ ( "a", E.int submission.a )
        , ( "b", E.int submission.b )
        , ( confirmationField, E.bool confirmed )
        ]



resetMatch : String -> String -> Cmd Msg
resetMatch api matchId =
    Http.post
        { url = api ++ "/matches/" ++ matchId ++ "/reset"
        , body = Http.emptyBody
        , expect = ApiError.expectNothing Mutated
        }


concedeMatch : String -> String -> String -> Cmd Msg
concedeMatch api matchId winnerId =
    postEmpty api ("/matches/" ++ matchId ++ "/concede") (E.object [ ( "winner", E.string winnerId ) ])


unstartMatch : String -> String -> Cmd Msg
unstartMatch api matchId =
    postEmpty api ("/matches/" ++ matchId ++ "/unstart") (E.object [])


postponeMatch : String -> String -> Cmd Msg
postponeMatch api matchId =
    postEmpty api ("/matches/" ++ matchId ++ "/postpone") (E.object [])


moveMatch : String -> String -> String -> Cmd Msg
moveMatch api matchId courtId =
    postEmpty api ("/matches/" ++ matchId ++ "/move") (E.object [ ( "court_id", E.string courtId ) ])


dispatch : String -> String -> Cmd Msg
dispatch api tid =
    Http.post
        { url = api ++ "/tournaments/" ++ tid ++ "/dispatch"
        , body = Http.emptyBody
        , expect =
            ApiError.expectJson Dispatched
                (D.map2 DispatchResult
                    (D.field "started" (D.list D.string))
                    (D.field "resting" D.int)
                )
        }


{-| POST a JSON body to an endpoint whose success body we ignore. -}
postEmpty : String -> String -> E.Value -> Cmd Msg
postEmpty api path body =
    Http.post { url = api ++ path, body = Http.jsonBody body, expect = ApiError.expectNothing Mutated }
